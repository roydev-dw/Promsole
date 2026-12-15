//! Exportar e importar los ajustes de Void (solo `Settings`, nunca sesión,
//! historial ni workspaces) en un único archivo JSON.

use std::path::{Path, PathBuf};

use crate::model::{self, Settings};

/// Versión del formato del archivo. Un archivo con `formato` mayor se rechaza.
pub const FORMATO: u64 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorConfig {
    /// No es un JSON de configuración de Void (otra app, otro tipo o dañado).
    NoEsConfig,
    /// Lo exportó una versión de Void con un formato más nuevo.
    FormatoNuevo,
    Leer,
    Guardar,
}

impl ErrorConfig {
    /// Texto para el usuario: sin detalles internos.
    pub fn mensaje(&self) -> &'static str {
        match self {
            Self::NoEsConfig => "Ese archivo no es una configuración de Void.",
            Self::FormatoNuevo => "Ese archivo es de una versión más nueva de Void. Actualiza Void para importarlo.",
            Self::Leer => "No se pudo leer el archivo.",
            Self::Guardar => "No se pudo guardar el archivo.",
        }
    }
}

/// Nombre propuesto en el diálogo de guardar.
pub fn nombre_por_defecto() -> String {
    format!("void-configuracion-{}.json", chrono::Local::now().format("%Y-%m-%d"))
}

/// Contenido del archivo exportado.
pub fn serializar(s: &Settings, exportado: &str) -> String {
    let doc = serde_json::json!({
        "app": "Void",
        "tipo": "configuracion",
        "formato": FORMATO,
        "version_void": env!("CARGO_PKG_VERSION"),
        "exportado": exportado,
        "ajustes": s,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Valida el archivo y devuelve los ajustes. Nunca entra en pánico. Los campos
/// que falten toman su valor por defecto y los desconocidos se ignoran
/// (`Settings` no usa `deny_unknown_fields`).
pub fn parsear(texto: &str) -> Result<Settings, ErrorConfig> {
    let doc: serde_json::Value = serde_json::from_str(texto).map_err(|_| ErrorConfig::NoEsConfig)?;
    if doc.get("app").and_then(|v| v.as_str()) != Some("Void")
        || doc.get("tipo").and_then(|v| v.as_str()) != Some("configuracion")
    {
        return Err(ErrorConfig::NoEsConfig);
    }
    let formato = doc.get("formato").and_then(|v| v.as_u64()).ok_or(ErrorConfig::NoEsConfig)?;
    if formato > FORMATO {
        return Err(ErrorConfig::FormatoNuevo);
    }
    let ajustes = doc.get("ajustes").filter(|v| v.is_object()).ok_or(ErrorConfig::NoEsConfig)?;
    let mut s: Settings = serde_json::from_value(ajustes.clone()).map_err(|_| ErrorConfig::NoEsConfig)?;
    // Un valor fuera de rango editado a mano no debe romper la interfaz.
    s.font_size = s.font_size.clamp(model::FONT_SIZE_MIN, model::FONT_SIZE_MAX);
    s.line_height = s.line_height.clamp(model::LINE_HEIGHT_MIN, model::LINE_HEIGHT_MAX);
    s.min_contrast = s.min_contrast.clamp(model::MIN_CONTRAST_OFF, model::MIN_CONTRAST_MAX);
    Ok(s)
}

pub fn exportar_a(ruta: &Path, s: &Settings) -> Result<(), ErrorConfig> {
    let texto = serializar(s, &chrono::Local::now().to_rfc3339());
    std::fs::write(ruta, texto).map_err(|_| ErrorConfig::Guardar)
}

/// Ruta de la copia de seguridad de `settings.json` en la carpeta de datos.
fn ruta_respaldo() -> PathBuf {
    let marca = chrono::Local::now().format("%Y%m%d-%H%M%S");
    crate::shell::data_dir().join(format!("settings.respaldo-{marca}.json"))
}

/// Lee y valida `ruta`, respalda los ajustes actuales (`actual`) y escribe el
/// `settings.json` nuevo. Si algo falla antes de escribir, no toca nada.
pub fn importar_desde(ruta: &Path, actual: &Settings) -> Result<Settings, ErrorConfig> {
    let texto = std::fs::read_to_string(ruta).map_err(|_| ErrorConfig::Leer)?;
    let nuevo = parsear(&texto)?;
    let dir = crate::shell::data_dir();
    std::fs::create_dir_all(&dir).map_err(|_| ErrorConfig::Guardar)?;
    // Copia del archivo real si existe (conserva campos que esta versión no
    // conozca); si aún no se guardó nunca, los ajustes en memoria.
    let origen = model::settings_path();
    let respaldo = ruta_respaldo();
    if origen.exists() {
        std::fs::copy(&origen, &respaldo).map_err(|_| ErrorConfig::Guardar)?;
    } else {
        let bytes = serde_json::to_vec(actual).map_err(|_| ErrorConfig::Guardar)?;
        std::fs::write(&respaldo, bytes).map_err(|_| ErrorConfig::Guardar)?;
    }
    let bytes = serde_json::to_vec(&nuevo).map_err(|_| ErrorConfig::Guardar)?;
    let tmp = origen.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|_| ErrorConfig::Guardar)?;
    std::fs::rename(&tmp, &origen).map_err(|_| ErrorConfig::Guardar)?;
    Ok(nuevo)
}

/// Diálogo nativo de guardar. Es modal y corre en el hilo de la interfaz
/// (así lo hace `rfd` en macOS y Windows); `None` si se cancela.
pub fn elegir_destino() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Exportar configuración")
        .add_filter("Configuración de Void (*.json)", &["json"])
        .set_file_name(nombre_por_defecto())
        .save_file()
}

/// Diálogo nativo de abrir, filtrado a *.json; `None` si se cancela.
pub fn elegir_origen() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Importar configuración")
        .add_filter("Configuración de Void (*.json)", &["json"])
        .pick_file()
}

/// Flags `--export-config` / `--import-config`: mismos caminos que la interfaz,
/// sin diálogos. Devuelve el código de salida.
pub fn cli(args: &[String]) -> Option<i32> {
    let pos = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1));
    let actual: Settings = model::load_json(&model::settings_path());
    if let Some(p) = pos("--export-config") {
        return Some(match exportar_a(Path::new(p), &actual) {
            Ok(()) => {
                println!("Configuración exportada.");
                0
            }
            Err(e) => {
                eprintln!("{}", e.mensaje());
                1
            }
        });
    }
    if let Some(p) = pos("--import-config") {
        return Some(match importar_desde(Path::new(p), &actual) {
            Ok(_) => {
                println!("Configuración importada. La anterior quedó respaldada.");
                0
            }
            Err(e) => {
                eprintln!("{}", e.mensaje());
                1
            }
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distinta() -> Settings {
        let mut s = Settings::default();
        s.theme = "Dracula".into();
        s.font_size = 17.0;
        s.compact_mode = !s.compact_mode;
        s.initials = Some("GS".into());
        s.notify_ignore = vec!["vim".into(), "htop".into()];
        s
    }

    #[test]
    fn ida_y_vuelta() {
        let s = distinta();
        let t = parsear(&serializar(&s, "2026-12-14T10:00:00-03:00")).unwrap();
        assert_eq!(serde_json::to_value(&t).unwrap(), serde_json::to_value(&s).unwrap());
    }

    #[test]
    fn cabecera_del_archivo() {
        let v: serde_json::Value = serde_json::from_str(&serializar(&Settings::default(), "x")).unwrap();
        assert_eq!(v["app"], "Void");
        assert_eq!(v["tipo"], "configuracion");
        assert_eq!(v["formato"], FORMATO);
        assert_eq!(v["version_void"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn otra_app_o_tipo_se_rechaza() {
        let ok = serializar(&Settings::default(), "x");
        let otra_app = ok.replace("\"Void\"", "\"Otra\"");
        assert_eq!(parsear(&otra_app).err().unwrap(), ErrorConfig::NoEsConfig);
        let otro_tipo = ok.replace("\"configuracion\"", "\"sesion\"");
        assert_eq!(parsear(&otro_tipo).err().unwrap(), ErrorConfig::NoEsConfig);
    }

    #[test]
    fn formato_mas_nuevo_se_rechaza() {
        let t = r#"{"app":"Void","tipo":"configuracion","formato":2,"ajustes":{}}"#;
        assert_eq!(parsear(t).err().unwrap(), ErrorConfig::FormatoNuevo);
    }

    #[test]
    fn entrada_basura_no_entra_en_panico() {
        for t in ["", "no es json", "[]", "null", "42", "{}", r#"{"app":"Void"}"#,
            r#"{"app":"Void","tipo":"configuracion","formato":"1","ajustes":{}}"#,
            r#"{"app":"Void","tipo":"configuracion","formato":1}"#,
            r#"{"app":"Void","tipo":"configuracion","formato":1,"ajustes":[]}"#,
            r#"{"app":"Void","tipo":"configuracion","formato":1,"ajustes":{"font_size":"grande"}}"#]
        {
            assert_eq!(parsear(t).err().unwrap(), ErrorConfig::NoEsConfig, "{t}");
        }
    }

    #[test]
    fn campos_que_faltan_toman_su_valor_por_defecto() {
        let t = r#"{"app":"Void","tipo":"configuracion","formato":1,"ajustes":{"theme":"Dracula"}}"#;
        let s = parsear(t).unwrap();
        let d = Settings::default();
        assert_eq!(s.theme, "Dracula");
        assert_eq!(s.font_size, d.font_size);
        assert_eq!(s.close_on_exit, d.close_on_exit);
        assert_eq!(s.line_height, d.line_height);
    }

    #[test]
    fn campos_desconocidos_se_ignoran() {
        let t = r#"{"app":"Void","tipo":"configuracion","formato":1,"futuro":true,"ajustes":{"theme":"Dracula","algo_nuevo":[1,2]}}"#;
        assert_eq!(parsear(t).unwrap().theme, "Dracula");
    }

    #[test]
    fn valores_fuera_de_rango_se_acotan() {
        let t = r#"{"app":"Void","tipo":"configuracion","formato":1,"ajustes":{"font_size":900,"line_height":0}}"#;
        let s = parsear(t).unwrap();
        assert_eq!(s.font_size, model::FONT_SIZE_MAX);
        assert_eq!(s.line_height, model::LINE_HEIGHT_MIN);
    }
}
