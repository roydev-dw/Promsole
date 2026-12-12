//! Detección y apertura de enlaces (URLs y rutas `archivo:línea:col`) en el
//! texto de la terminal. Todo lo de detección es puro y no toca el disco.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    Url(String),
    File {
        path: String,
        line: Option<u32>,
        col: Option<u32>,
    },
}

/// Comando por defecto para abrir archivos en el editor.
pub const DEFAULT_EDITOR_COMMAND: &str = "code -g {file}:{line}";

const URL_SCHEMES: [&str; 3] = ["https://", "http://", "file://"];

fn is_trailing_punct(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '>' | '`')
}

fn closer_of(c: char) -> Option<char> {
    match c {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    }
}

/// Quita puntuación final; `)]}` sólo se quitan si no están balanceados.
fn trim_trailing(chars: &[char]) -> usize {
    let mut end = chars.len();
    while end > 0 {
        let c = chars[end - 1];
        if is_trailing_punct(c) {
            end -= 1;
        } else if let Some(open) = closer_of(c) {
            let opens = chars[..end].iter().filter(|&&x| x == open).count();
            let closes = chars[..end].iter().filter(|&&x| x == c).count();
            if closes > opens {
                end -= 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    end
}

fn starts_with_at(chars: &[char], at: usize, pat: &str) -> bool {
    let mut i = at;
    for p in pat.chars() {
        if chars.get(i) != Some(&p) {
            return false;
        }
        i += 1;
    }
    true
}

fn has_extension(path: &[char]) -> bool {
    let Some(dot) = path.iter().rposition(|&c| c == '.') else {
        return false;
    };
    let ext = &path[dot + 1..];
    dot > 0
        && path[dot - 1] != '/'
        && !ext.is_empty()
        && ext.len() <= 8
        && ext.iter().all(|c| c.is_alphanumeric())
        && ext.iter().any(|c| c.is_alphabetic())
}

fn path_chars_ok(path: &[char]) -> bool {
    !path.is_empty()
        && path
            .iter()
            .all(|&c| !c.is_control() && !matches!(c, '<' | '>' | '|' | '*' | '?' | '"' | '\\'))
}

/// Intenta leer `ruta[:línea[:col]]` en `tok`; devuelve el largo usado.
fn parse_file(tok: &[char]) -> Option<(usize, LinkTarget)> {
    // Separa hasta dos sufijos `:número` desde el final.
    let mut end = tok.len();
    let mut nums: Vec<u32> = Vec::new();
    while nums.len() < 2 {
        let digits = tok[..end]
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits == 0 || digits > 7 || end < digits + 2 || tok[end - digits - 1] != ':' {
            break;
        }
        let n: String = tok[end - digits..end].iter().collect();
        nums.push(n.parse().ok()?);
        end -= digits + 1;
    }
    nums.reverse();
    let path = &tok[..end];
    if !path_chars_ok(path) || path.last() == Some(&':') {
        return None;
    }
    let starts_special = path[0] == '/' || path[0] == '~' || path[0] == '.';
    let has_slash = path.contains(&'/');
    if !(has_slash || has_extension(path)) {
        return None;
    }
    // «/», «./» o «~» solos no son archivos.
    if path.iter().all(|&c| matches!(c, '/' | '.' | '~')) {
        return None;
    }
    // Números como «3.14» o versiones no son rutas si no hay `/`.
    if !has_slash && !starts_special && path.iter().all(|c| c.is_ascii_digit() || *c == '.') {
        return None;
    }
    let path_s: String = path.iter().collect();
    let target = LinkTarget::File {
        path: path_s,
        line: nums.first().copied(),
        col: nums.get(1).copied(),
    };
    Some((end + nums.iter().map(|n| n.to_string().len() + 1).sum::<usize>(), target))
}

/// Enlaces de una línea, con rangos en índices de `char`.
pub fn find_links(line: &str) -> Vec<(Range<usize>, LinkTarget)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let tok_start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        let tok = &chars[tok_start..i];

        // URL: el esquema puede ir precedido por `(`, `"`, `<`, etc.
        let scheme_at = (0..tok.len()).find(|&k| {
            URL_SCHEMES.iter().any(|s| starts_with_at(tok, k, s))
                && (k == 0 || !tok[k - 1].is_alphanumeric())
        });
        if let Some(k) = scheme_at {
            let rest = &tok[k..];
            let len = trim_trailing(rest);
            let scheme_len = URL_SCHEMES
                .iter()
                .find(|s| starts_with_at(rest, 0, s))
                .map(|s| s.len())
                .unwrap_or(0);
            if len > scheme_len {
                let url: String = rest[..len].iter().collect();
                out.push((tok_start + k..tok_start + k + len, LinkTarget::Url(url)));
            }
            continue;
        }

        // Archivo: se pelan envoltorios al inicio y puntuación al final.
        let mut s = 0;
        while s < tok.len() && matches!(tok[s], '(' | '[' | '{' | '"' | '\'' | '<' | '`') {
            s += 1;
        }
        let body = &tok[s..];
        let trimmed = trim_trailing(body);
        if trimmed == 0 {
            continue;
        }
        if let Some((used, target)) = parse_file(&body[..trimmed]) {
            out.push((tok_start + s..tok_start + s + used, target));
        }
    }
    out
}

fn expand_home(path: &str) -> PathBuf {
    if path == "~" || path.starts_with("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(path.trim_start_matches('~').trim_start_matches('/'));
        }
    }
    PathBuf::from(path)
}

/// Ruta absoluta del archivo si existe (relativa al `cwd` del panel).
pub fn resolve_file(cwd: &Path, path: &str) -> Option<PathBuf> {
    let p = expand_home(path);
    let full = if p.is_absolute() { p } else { cwd.join(p) };
    full.exists().then_some(full)
}

/// Argumentos del comando del editor, con `{file}` y `{line}` sustituidos. Cada
/// palabra se sustituye por separado: las rutas con espacios no se parten.
pub fn editor_args(template: &str, file: &str, line: Option<u32>) -> Vec<String> {
    let line = line.unwrap_or(1).to_string();
    let template = if template.trim().is_empty() {
        DEFAULT_EDITOR_COMMAND
    } else {
        template
    };
    template
        .split_whitespace()
        .map(|w| w.replace("{file}", file).replace("{line}", &line))
        .collect()
}

#[cfg(target_os = "windows")]
fn open_with_system(arg: &str) -> std::io::Result<std::process::Child> {
    let mut cmd = Command::new("cmd");
    cmd.args(["/c", "start", "", arg]);
    crate::updates::hide_console(&mut cmd);
    cmd.spawn()
}

#[cfg(not(target_os = "windows"))]
fn open_with_system(arg: &str) -> std::io::Result<std::process::Child> {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";
    Command::new(opener).arg(arg).spawn()
}

/// Comando del editor. En Windows pasa por `cmd /c` para que funcionen los
/// lanzadores `.cmd` (como `code`) y sin abrir una consola.
fn editor_command(prog: &str, rest: &[String]) -> Command {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.arg("/c").arg(prog).args(rest);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new(prog);
        c.args(rest);
        c
    };
    crate::updates::hide_console(&mut cmd);
    cmd
}

/// Abre el enlace sin bloquear la interfaz. Los archivos van al editor y, si
/// éste falla, al programa predeterminado del sistema.
pub fn open_link(target: &LinkTarget, cwd: &Path, editor_cmd: &str) {
    match target {
        LinkTarget::Url(url) => {
            let url = url.clone();
            std::thread::spawn(move || {
                if let Ok(mut c) = open_with_system(&url) {
                    let _ = c.wait();
                }
            });
        }
        LinkTarget::File { path, line, .. } => {
            let Some(full) = resolve_file(cwd, path) else {
                return;
            };
            let file = full.to_string_lossy().into_owned();
            let args = editor_args(editor_cmd, &file, *line);
            std::thread::spawn(move || {
                let ok = match args.split_first() {
                    Some((prog, rest)) => editor_command(prog, rest)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false),
                    None => false,
                };
                if !ok {
                    if let Ok(mut c) = open_with_system(&file) {
                        let _ = c.wait();
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(s: &str) -> Vec<String> {
        find_links(s)
            .into_iter()
            .filter_map(|(_, t)| match t {
                LinkTarget::Url(u) => Some(u),
                _ => None,
            })
            .collect()
    }

    fn file(path: &str, line: Option<u32>, col: Option<u32>) -> LinkTarget {
        LinkTarget::File {
            path: path.into(),
            line,
            col,
        }
    }

    #[test]
    fn url_simple_y_puntuacion_final() {
        assert_eq!(urls("ver https://example.com/a."), ["https://example.com/a"]);
        assert_eq!(urls("http://x.cl/a?b=1, luego"), ["http://x.cl/a?b=1"]);
        assert_eq!(urls("¿https://x.cl?"), ["https://x.cl"]);
    }

    #[test]
    fn url_parentesis_balanceados() {
        assert_eq!(urls("(https://x.cl/a)"), ["https://x.cl/a"]);
        assert_eq!(
            urls("https://es.wikipedia.org/wiki/Rust_(lenguaje)"),
            ["https://es.wikipedia.org/wiki/Rust_(lenguaje)"]
        );
        assert_eq!(
            urls("(https://es.wikipedia.org/wiki/Rust_(lenguaje))."),
            ["https://es.wikipedia.org/wiki/Rust_(lenguaje)"]
        );
        assert_eq!(urls("[https://x.cl/a]"), ["https://x.cl/a"]);
    }

    #[test]
    fn url_rango_en_indices_de_char() {
        let l = find_links("ñandú https://x.cl fin");
        assert_eq!(l[0].0, 6..18);
        assert_eq!(l[0].1, LinkTarget::Url("https://x.cl".into()));
    }

    #[test]
    fn url_file_y_esquema_solo_no_cuenta() {
        assert_eq!(urls("file:///tmp/a.txt"), ["file:///tmp/a.txt"]);
        assert!(urls("http:// nada").is_empty());
        assert!(urls("ftp://x.cl").is_empty());
    }

    #[test]
    fn archivo_con_linea_y_columna() {
        let l = find_links("error en src/app.rs:2274");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0, 9..24);
        assert_eq!(l[0].1, file("src/app.rs", Some(2274), None));
        let l = find_links("./a/b.rs:10:5:");
        assert_eq!(l[0].1, file("./a/b.rs", Some(10), Some(5)));
        assert_eq!(l[0].0, 0..13);
    }

    #[test]
    fn archivo_absoluto_y_home() {
        assert_eq!(find_links("/abs/x.txt")[0].1, file("/abs/x.txt", None, None));
        assert_eq!(find_links("~/x.md:3")[0].1, file("~/x.md", Some(3), None));
        assert_eq!(
            find_links("(src/lib.rs:7)")[0].1,
            file("src/lib.rs", Some(7), None)
        );
    }

    #[test]
    fn archivo_requiere_barra_o_extension() {
        assert_eq!(find_links("Cargo.toml")[0].1, file("Cargo.toml", None, None));
        assert!(find_links("hola.").is_empty());
        assert!(find_links("hola mundo").is_empty());
        assert!(find_links("3.14").is_empty());
        assert!(find_links("12:30").is_empty());
        assert!(find_links("/").is_empty());
    }

    #[test]
    fn varios_enlaces_en_una_linea() {
        let l = find_links("a.rs:1 y https://x.cl");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].1, file("a.rs", Some(1), None));
        assert_eq!(l[1].1, LinkTarget::Url("https://x.cl".into()));
    }

    #[test]
    fn editor_args_sustituye_y_usa_linea_1() {
        assert_eq!(
            editor_args("code -g {file}:{line}", "/a b/c.rs", Some(9)),
            ["code", "-g", "/a b/c.rs:9"]
        );
        assert_eq!(
            editor_args("code -g {file}:{line}", "/x.rs", None),
            ["code", "-g", "/x.rs:1"]
        );
        assert_eq!(editor_args("", "/x.rs", None), ["code", "-g", "/x.rs:1"]);
    }

    #[test]
    fn resolve_file_solo_si_existe() {
        let dir = std::env::temp_dir().join(format!("void-rift_links_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "x").unwrap();
        assert_eq!(resolve_file(&dir, "src/a.rs"), Some(dir.join("src/a.rs")));
        assert_eq!(resolve_file(&dir, "src/nada.rs"), None);
        let abs = dir.join("src/a.rs");
        assert_eq!(resolve_file(Path::new("/"), abs.to_str().unwrap()), Some(abs));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
