//! Hooks de Claude Code que avisan a Void cuándo Claude trabaja (OSC 9;4).
//!
//! Claude Code solo emite ese progreso en una lista de terminales; en Void no.
//! Los hooks devuelven `terminalSequence` (solo en sesiones interactivas) y
//! Claude Code escribe la secuencia por su cuenta. Se guardan en
//! `~/.claude/settings.json` marcados con `void-rift-hook` para poder quitarlos.
//!
//! Límite en Windows: el comando es de shell POSIX (Git Bash); sin Git Bash
//! Claude Code usa PowerShell y el hook falla sin efecto.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const MARKER: &str = "void-rift-hook";
/// Tipos de `Notification` en que Claude espera al usuario (confirmados en la
/// documentación de hooks de Claude Code).
const NEEDS_YOU_MATCHER: &str = "permission_prompt|elicitation_dialog";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HooksStatus {
    NotInstalled,
    /// Hay entradas nuestras, pero distintas de las de esta versión.
    Outdated,
    Installed,
}

pub fn settings_path(home: &Path) -> PathBuf {
    home.join(".claude").join("settings.json")
}

fn backup_path(home: &Path) -> PathBuf {
    home.join(".claude").join("settings.json.void-backup")
}

/// Comando no-op fuera de Void; `seq` es el cuerpo del OSC (`9;4;3`).
fn command(seq: &str) -> String {
    format!(
        "[ \"$TERM_PROGRAM\" = Void ] && printf '%s' '{{\"terminalSequence\":\"\\u001b]{seq}\\u0007\"}}' || true # {MARKER}"
    )
}

/// (evento, matcher, secuencia). Trabajando = 3; parado = 0; esperando al
/// usuario (permiso o pregunta) = 4 (pausa), que Void muestra como «Claude te
/// necesita». `PostToolUse` vuelve a marcar «trabajando» tras aprobar.
/// `SubagentStop` no limpia: el turno sigue.
fn entries() -> Vec<(&'static str, Option<&'static str>, &'static str)> {
    vec![
        ("UserPromptSubmit", None, "9;4;3"),
        ("PostToolUse", None, "9;4;3"),
        ("Notification", Some(NEEDS_YOU_MATCHER), "9;4;4"),
        ("Stop", None, "9;4;0"),
        ("StopFailure", None, "9;4;0"),
        ("Interrupt", None, "9;4;0"),
        ("SessionEnd", None, "9;4;0"),
    ]
}

fn group(matcher: Option<&str>, seq: &str) -> Value {
    let mut g = Map::new();
    if let Some(m) = matcher {
        g.insert("matcher".into(), json!(m));
    }
    g.insert("hooks".into(), json!([{ "type": "command", "command": command(seq) }]));
    Value::Object(g)
}

/// Comandos con la marca, por evento, ordenados.
fn marked(root: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return out };
    for (ev, groups) in hooks {
        for g in groups.as_array().into_iter().flatten() {
            for h in g.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                if let Some(c) = h.get("command").and_then(Value::as_str) {
                    if c.contains(MARKER) {
                        out.push((ev.clone(), c.to_string()));
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// Quita nuestras entradas y lo que quede vacío por ello.
fn strip(root: &mut Value) {
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    for groups in hooks.values_mut() {
        let Some(arr) = groups.as_array_mut() else { continue };
        for g in arr.iter_mut() {
            if let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) {
                let before = hs.len();
                hs.retain(|h| !h.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(MARKER)));
                if hs.len() != before && hs.is_empty() {
                    *g = Value::Null; // grupo que solo tenía lo nuestro
                }
            }
        }
        arr.retain(|g| !g.is_null());
    }
    hooks.retain(|_, v| !v.as_array().is_some_and(Vec::is_empty));
    if hooks.is_empty() {
        if let Some(o) = root.as_object_mut() {
            o.remove("hooks");
        }
    }
}

/// Lee el JSON; archivo ausente = objeto vacío; inválido = error en español.
fn read(home: &Path) -> Result<Value, String> {
    let path = settings_path(home);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({})),
        Err(e) => return Err(format!("No se pudo leer {}: {e}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v.is_object() => Ok(v),
        Ok(_) => Err(format!("{} no es un objeto JSON; no lo toco.", path.display())),
        Err(e) => Err(format!("{} no es JSON válido ({e}); arréglalo a mano y vuelve a intentarlo.", path.display())),
    }
}

/// Copia de respaldo única y escritura atómica (temporal + rename).
fn write(home: &Path, root: &Value) -> Result<(), String> {
    let path = settings_path(home);
    let io = |e: std::io::Error| format!("No se pudo escribir {}: {e}", path.display());
    std::fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
    if path.exists() && !backup_path(home).exists() {
        std::fs::copy(&path, backup_path(home)).map_err(io)?;
    }
    let tmp = path.with_extension("json.void-tmp");
    let mut text = serde_json::to_string_pretty(root).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, &path).map_err(io)
}

pub fn status(home: &Path) -> HooksStatus {
    let Ok(root) = read(home) else { return HooksStatus::NotInstalled };
    let have = marked(&root);
    if have.is_empty() {
        return HooksStatus::NotInstalled;
    }
    let mut want: Vec<(String, String)> =
        entries().into_iter().map(|(ev, _, seq)| (ev.to_string(), command(seq))).collect();
    want.sort();
    if have == want { HooksStatus::Installed } else { HooksStatus::Outdated }
}

/// Añade (o reemplaza) nuestros hooks sin tocar nada más.
pub fn install(home: &Path) -> Result<(), String> {
    let mut root = read(home)?;
    strip(&mut root);
    let obj = root.as_object_mut().unwrap();
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return Err("La clave «hooks» de settings.json no es un objeto; no la toco.".into());
    };
    for (ev, matcher, seq) in entries() {
        let Some(arr) = hooks.entry(ev).or_insert_with(|| json!([])).as_array_mut() else {
            return Err(format!("El hook «{ev}» de settings.json no es una lista; no lo toco."));
        };
        arr.push(group(matcher, seq));
    }
    write(home, &root)
}

/// Quita solo nuestras entradas. Si no había ninguna, no escribe.
pub fn uninstall(home: &Path) -> Result<(), String> {
    let mut root = read(home)?;
    if marked(&root).is_empty() {
        return Ok(());
    }
    strip(&mut root);
    write(home, &root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("void-rift-hooks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn load(home: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(settings_path(home)).unwrap()).unwrap()
    }

    #[test]
    fn instala_en_archivo_inexistente() {
        let home = temp_home("nuevo");
        assert_eq!(status(&home), HooksStatus::NotInstalled);
        install(&home).unwrap();
        assert_eq!(status(&home), HooksStatus::Installed);
        let v = load(&home);
        let c = v["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"].as_str().unwrap();
        assert!(c.contains("9;4;3") && c.contains(MARKER));
        assert_eq!(v["hooks"]["Notification"][0]["matcher"], "permission_prompt|elicitation_dialog");
        let n = v["hooks"]["Notification"][0]["hooks"][0]["command"].as_str().unwrap();
        assert!(n.contains("9;4;4") && !n.contains("9;4;0"), "{n}");
        // Parar sigue limpiando la barra.
        assert!(v["hooks"]["Stop"][0]["hooks"][0]["command"].as_str().unwrap().contains("9;4;0"));
        assert!(!backup_path(&home).exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn conserva_lo_ajeno_y_es_idempotente() {
        let home = temp_home("ajeno");
        std::fs::create_dir_all(settings_path(&home).parent().unwrap()).unwrap();
        let orig = json!({
            "model": "opus",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "echo hola" }] }] }
        });
        std::fs::write(settings_path(&home), orig.to_string()).unwrap();
        install(&home).unwrap();
        let once = load(&home);
        install(&home).unwrap();
        assert_eq!(load(&home), once);
        assert_eq!(once["model"], "opus");
        assert_eq!(once["hooks"]["Stop"][0]["hooks"][0]["command"], "echo hola");
        assert_eq!(once["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(std::fs::read_to_string(backup_path(&home)).unwrap(), orig.to_string());
        // Quitar deja exactamente lo original.
        uninstall(&home).unwrap();
        assert_eq!(load(&home), orig);
        assert_eq!(status(&home), HooksStatus::NotInstalled);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn conserva_el_orden_de_las_claves() {
        let home = temp_home("orden");
        std::fs::create_dir_all(settings_path(&home).parent().unwrap()).unwrap();
        std::fs::write(settings_path(&home), r#"{"zeta": 1, "alfa": 2}"#).unwrap();
        install(&home).unwrap();
        let text = std::fs::read_to_string(settings_path(&home)).unwrap();
        assert!(text.find("zeta").unwrap() < text.find("alfa").unwrap(), "{text}");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn desinstalar_limpia_lo_vacio_y_detecta_desactualizado() {
        let home = temp_home("vacio");
        install(&home).unwrap();
        let mut v = load(&home);
        v["hooks"]["Stop"][0]["hooks"][0]["command"] = json!("vieja # void-rift-hook");
        std::fs::write(settings_path(&home), v.to_string()).unwrap();
        assert_eq!(status(&home), HooksStatus::Outdated);
        install(&home).unwrap();
        assert_eq!(status(&home), HooksStatus::Installed);
        uninstall(&home).unwrap();
        assert_eq!(load(&home), json!({}));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn rechaza_json_invalido_sin_escribir() {
        let home = temp_home("invalido");
        std::fs::create_dir_all(settings_path(&home).parent().unwrap()).unwrap();
        std::fs::write(settings_path(&home), "{ no es json").unwrap();
        let e = install(&home).unwrap_err();
        assert!(e.contains("no es JSON válido"), "{e}");
        assert!(uninstall(&home).is_err());
        assert_eq!(std::fs::read_to_string(settings_path(&home)).unwrap(), "{ no es json");
        assert!(!backup_path(&home).exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    /// El comando de verdad: JSON válido dentro de /bin/sh y no-op fuera de Void.
    #[cfg(unix)]
    #[test]
    fn el_comando_emite_json_valido_solo_en_void() {
        let run = |term: &str| {
            let o = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(command("9;4;3"))
                .env("TERM_PROGRAM", term)
                .output()
                .unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stdout).unwrap()
        };
        let v: Value = serde_json::from_str(&run("Void")).unwrap();
        assert_eq!(v["terminalSequence"], "\u{1b}]9;4;3\u{7}");
        assert_eq!(run("iTerm.app"), "");
    }
}
