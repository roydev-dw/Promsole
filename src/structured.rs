//! Parser heurístico de salida de terminal en segmentos estructurados.
//! Entrada: líneas de texto plano (sin códigos ANSI).
//! Salida: Vec<Segment> para renderizado estructurado.

use std::ops::Range;

/// Estado de un ítem de lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemStatus {
    Ok,
    Fail,
    Progress,
}

/// Un ítem individual con estado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub status: ItemStatus,
    pub text: String,
    pub line: usize,
}

/// Segmentos estructurados detectados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Section(String),                       // encabezado de sección
    KeyValues(Vec<(String, String)>),      // tarjetas clave/valor
    Items(Vec<Item>),                      // lista con estado
    Warning { title: String, detail: Vec<String> },
    /// Aviso de actualización (dos versiones semver separadas por `→` o `->`).
    /// `text` es la línea recortada (sin el prefijo `npm notice `);
    /// `command` es el comando sugerido, si aparece entre comillas/backticks
    /// en la misma línea o en la siguiente (esa línea se consume dentro del Hint).
    Hint { text: String, command: Option<String> },
    Text(Range<usize>),                    // rango de líneas (índices de entrada) que se pinta tal cual
}

/// Devuelve true si hay al menos un segmento distinto de Text.
pub fn is_structured(segs: &[Segment]) -> bool {
    segs.iter().any(|s| !matches!(s, Segment::Text(_)))
}

/// Comprueba si un carácter es un spinner de progreso.
fn is_progress_spinner(ch: char) -> bool {
    matches!(ch,
        '⠋' | '⠙' | '⠹' | '⠸' | '⠼' | '⠴' | '⠦' | '⠧' | '⠇' | '⠏' |
        '◐' | '◓' | '◑' | '◒' | '◌'
    )
}

/// Comprueba si un carácter es un símbolo de éxito (Ok).
fn is_ok_symbol(ch: char) -> bool {
    matches!(ch, '✓' | '✔' | '√' | '✅')
}

/// Comprueba si un carácter es un símbolo de fallo (Fail).
fn is_fail_symbol(ch: char) -> bool {
    matches!(ch, '✗' | '✘' | '✖' | '❌')
}

/// Comprueba si una línea empieza con un símbolo de Item (Ok/Fail/Progress).
fn starts_with_item_symbol(line: &str) -> Option<ItemStatus> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let first_char = trimmed.chars().next().unwrap();
    if is_ok_symbol(first_char) {
        Some(ItemStatus::Ok)
    } else if is_fail_symbol(first_char) {
        Some(ItemStatus::Fail)
    } else if is_progress_spinner(first_char) {
        Some(ItemStatus::Progress)
    } else {
        None
    }
}

/// Comprueba si una línea es un encabezado de Warning.
fn is_warning_header(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return None;
    }

    // Símbolos de warning
    if let Some(first) = trimmed.chars().next() {
        if first == '⚠' || first == '▲' {
            // Saltar el símbolo y posible U+FE0F (variation selector)
            let rest = trimmed[first.len_utf8()..].trim_start_matches('\u{FE0F}').trim_start();
            return Some(rest.trim_start_matches(':').trim().to_string());
        }
    }

    // Palabras clave (case-insensitive)
    let lower = trimmed.to_lowercase();
    for kw in ["warning", "warn", "aviso", "advertencia"] {
        if let Some(_rest) = lower.strip_prefix(kw) {
            let _rest = _rest.trim_start_matches(':').trim();
            // Solo matchea si la palabra clave está al inicio o precedida por espacio
            // y seguida de ':' o espacio o fin
            let before_ok = lower.as_bytes().get(kw.len()).map_or(true, |&b| b == b':' || b == b' ' || b == b'\t');
            if before_ok {
                return Some(trimmed[kw.len()..].trim_start_matches(':').trim().to_string());
            }
        }
    }
    None
}

/// Comprueba si una línea es clave:valor válida para KeyValues.
fn parse_key_value(line: &str) -> Option<(String, String)> {
    parse_key_value_con_vacio(line, false)
}

/// Igual que `parse_key_value`; con `permitir_vacio` acepta `clave:` sin valor.
fn parse_key_value_con_vacio(line: &str, permitir_vacio: bool) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    if es_linea_de_version(trimmed) {
        return None;
    }

    // No debe empezar con símbolo de Item o Warning
    if starts_with_item_symbol(trimmed).is_some() || is_warning_header(trimmed).is_some() {
        return None;
    }

    // Buscar separadores en orden de prioridad
    let separators = [":", "→", "->", "="];
    let mut best: Option<(String, String)> = None;
    let mut best_sep_len = 0;

    for sep in separators {
        if let Some(idx) = trimmed.find(sep) {
            let key = trimmed[..idx].trim();
            let val = trimmed[idx + sep.len()..].trim();

            // Validaciones de clave
            if key.is_empty() || key.len() > 40 {
                continue;
            }
            if key.chars().next().map_or(false, |c| c.is_ascii_digit()) {
                continue;
            }
            if key.contains('/') || key.contains('\\') || key.contains("://") {
                continue;
            }
            if !key.chars().any(|c| c.is_alphabetic()) {
                continue;
            }

            // Validaciones de valor
            if val.len() > 60 {
                continue;
            }
            if val.is_empty() && !(permitir_vacio && sep == ":") {
                continue;
            }

            // Preferir separador más largo (-> sobre :)
            if sep.len() > best_sep_len {
                best = Some((key.to_string(), val.to_string()));
                best_sep_len = sep.len();
            }
        }
    }
    best
}

/// Comprueba si un token es una versión semver (`1.2.3`, `v1.2.3`, `1.2.3-beta.1`).
fn es_version(token: &str) -> bool {
    let limpio = token.trim_matches(|c: char| !c.is_alphanumeric());
    let limpio = limpio.strip_prefix('v').unwrap_or(limpio);
    let nucleo = limpio.split(|c| c == '-' || c == '+').next().unwrap_or("");
    let partes: Vec<&str> = nucleo.split('.').collect();
    partes.len() == 3 && partes.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Comprueba si la línea tiene `versión → versión` (o `->`).
fn es_linea_de_version(line: &str) -> bool {
    for flecha in ["→", "->"] {
        for (idx, _) in line.match_indices(flecha) {
            let izquierda = line[..idx].split_whitespace().last();
            let derecha = line[idx + flecha.len()..].split_whitespace().next();
            if let (Some(i), Some(d)) = (izquierda, derecha) {
                if es_version(i) && es_version(d) {
                    return true;
                }
            }
        }
    }
    false
}

/// Quita el prefijo `npm notice ` (npm lo antepone a cada línea del aviso).
fn quitar_prefijo_npm(line: &str) -> &str {
    let trimmed = line.trim();
    match trimmed.strip_prefix("npm notice") {
        Some(resto) => resto.trim_start(),
        None => trimmed,
    }
}

/// Extrae el primer texto entre comillas dobles o backticks.
fn extraer_entre_comillas(s: &str) -> Option<String> {
    for delimitador in ['"', '`'] {
        if let Some(inicio) = s.find(delimitador) {
            let resto = &s[inicio + 1..];
            if let Some(fin) = resto.find(delimitador) {
                let contenido = resto[..fin].trim();
                if !contenido.is_empty() {
                    return Some(contenido.to_string());
                }
            }
        }
    }
    None
}

/// Extrae el comando de la línea siguiente al aviso: `Run "…"`, `Ejecuta "…" para…`
/// o una línea que es solo un comando (`pnpm self-update`).
fn comando_en_linea_siguiente(line: &str) -> Option<String> {
    let texto = quitar_prefijo_npm(line);
    if texto.is_empty() {
        return None;
    }
    let minuscula = texto.to_lowercase();
    let primera = minuscula.split_whitespace().next().unwrap_or("");
    if ["run", "ejecuta", "execute", "use", "usa", "corre"].contains(&primera) {
        return extraer_entre_comillas(texto);
    }
    let sin_prompt = texto.strip_prefix("$ ").unwrap_or(texto);
    let programa = sin_prompt.split_whitespace().next().unwrap_or("");
    let programas = ["npm", "pnpm", "yarn", "npx", "bun", "corepack", "brew", "pip", "pip3", "cargo", "rustup", "winget", "sudo", "apt"];
    if programas.contains(&programa) && !sin_prompt.contains(['"', '`']) && sin_prompt.len() <= 100 {
        return Some(sin_prompt.to_string());
    }
    None
}

/// Intenta leer un Hint en `lines[i]`; devuelve el segmento y cuántas líneas consume.
fn parse_hint(lines: &[&str], i: usize) -> Option<(Segment, usize)> {
    let line = lines[i];
    if line.trim().is_empty()
        || starts_with_item_symbol(line).is_some()
        || is_warning_header(line).is_some()
    {
        return None;
    }
    let texto = quitar_prefijo_npm(line);
    if !es_linea_de_version(texto) {
        return None;
    }
    if let Some(comando) = extraer_entre_comillas(texto) {
        return Some((Segment::Hint { text: texto.to_string(), command: Some(comando) }, 1));
    }
    if let Some(siguiente) = lines.get(i + 1) {
        if let Some(comando) = comando_en_linea_siguiente(siguiente) {
            return Some((Segment::Hint { text: texto.to_string(), command: Some(comando) }, 2));
        }
    }
    Some((Segment::Hint { text: texto.to_string(), command: None }, 1))
}

/// Comprueba si una línea es un encabezado de Section.
fn is_section_header(line: &str, next_non_empty: Option<&str>) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > 40 {
        return None;
    }

    // Caso 1: toda en MAYÚSCULAS con al menos 2 letras
    let has_letters = trimmed.chars().any(|c| c.is_alphabetic());
    let all_upper = trimmed.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
    if has_letters && trimmed.chars().filter(|c| c.is_alphabetic()).count() >= 2 && all_upper {
        return Some(trimmed.to_string());
    }

    // Caso 2: termina en ':' sin nada después y la siguiente línea no vacía existe
    if trimmed.ends_with(':') && !trimmed[..trimmed.len()-1].trim().is_empty() {
        if next_non_empty.is_some() {
            return Some(trimmed[..trimmed.len()-1].trim().to_string());
        }
    }
    None
}

/// Parser principal O(n) sobre líneas de texto plano.
pub fn parse(lines: &[&str]) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut i = 0;
    let n = lines.len();

    while i < n {
        let line = lines[i];

        // Saltar líneas vacías entre segmentos estructurados
        if line.trim().is_empty() {
            i += 1;
            continue;
        }

        if let Some((hint, consumidas)) = parse_hint(lines, i) {
            segments.push(hint);
            i += consumidas;
            continue;
        }

        // Intentar Section
        if let Some(section_title) = is_section_header(line, next_non_empty_line(lines, i + 1)) {
            segments.push(Segment::Section(section_title));
            i += 1;
            continue;
        }

        // Intentar KeyValues (necesita al menos 2 consecutivas)
        let mut kv_pairs = Vec::new();
        let mut j = i;
        while j < n {
            if let Some(kv) = parse_key_value_con_vacio(lines[j], !kv_pairs.is_empty()) {
                kv_pairs.push(kv);
                j += 1;
            } else {
                break;
            }
        }
        while kv_pairs.last().map_or(false, |(_, v)| v.is_empty()) {
            kv_pairs.pop();
            j -= 1;
        }
        if kv_pairs.len() >= 2 {
            segments.push(Segment::KeyValues(kv_pairs));
            i = j;
            continue;
        }

        // Intentar Items (agrupar consecutivos)
        let mut items = Vec::new();
        j = i;
        while j < n {
            if let Some(status) = starts_with_item_symbol(lines[j]) {
                let trimmed = lines[j].trim_start();
                let first_char_len = trimmed.chars().next().map_or(0, |c| c.len_utf8());
                let text = trimmed[first_char_len..].trim_start().to_string();
                items.push(Item { status, text, line: j });
                j += 1;
            } else {
                break;
            }
        }
        if !items.is_empty() {
            segments.push(Segment::Items(items));
            i = j;
            continue;
        }

        // Intentar Warning
        if let Some(title) = is_warning_header(line) {
            let mut detail = Vec::new();
            j = i + 1;
            while j < n {
                let l = lines[j];
                if l.trim().is_empty() {
                    break;
                }
                if l.starts_with(' ') || l.starts_with('\t') {
                    detail.push(l.trim().to_string());
                    j += 1;
                } else {
                    break;
                }
            }
            segments.push(Segment::Warning { title, detail });
            i = j;
            continue;
        }

        // Text: acumular rango consecutivo
        let text_start = i;
        while i < n {
            let l = lines[i];
            // Cortar si empieza un segmento estructurado en la siguiente línea
            let is_structured_start = !l.trim().is_empty() && (
                is_section_header(l, next_non_empty_line(lines, i + 1)).is_some() ||
                parse_key_value(l).is_some() ||
                starts_with_item_symbol(l).is_some() ||
                is_warning_header(l).is_some() ||
                parse_hint(lines, i).is_some()
            );
            // También cortar si la siguiente línea iniciaría KeyValues (necesitamos lookahead de 2)
            if i + 1 < n {
                if parse_key_value(l).is_some() && parse_key_value(lines[i + 1]).is_some() {
                    break;
                }
            }
            if is_structured_start && i != text_start {
                break;
            }
            i += 1;
        }
        if i > text_start {
            segments.push(Segment::Text(text_start..i));
        } else {
            // Línea individual que no matchea nada -> Text de una línea
            segments.push(Segment::Text(i..i+1));
            i += 1;
        }
    }

    // Fusionar Text adyacentes
    let mut merged = Vec::new();
    for seg in segments {
        if let Segment::Text(range) = seg {
            if let Some(Segment::Text(last_range)) = merged.last_mut() {
                if last_range.end == range.start {
                    last_range.end = range.end;
                    continue;
                }
            }
            merged.push(Segment::Text(range));
        } else {
            merged.push(seg);
        }
    }
    merged
}

/// Busca la siguiente línea no vacía a partir de idx.
fn next_non_empty_line<'a>(lines: &'a [&'a str], idx: usize) -> Option<&'a str> {
    for i in idx..lines.len() {
        if !lines[i].trim().is_empty() {
            return Some(lines[i]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_referencia_mfe_sms() {
        let input = [
            "CONFIGURACIÓN",
            "Puerto de dev: 5182",
            "Puerto de preview: 4329",
            "Prefijo de Tailwind: sms",
            "RESULTADO",
            "✓ Archivos creados en ../haddacloud-mfe-sms",
            "✓ Configuración de Mongo → docs/mongo-config.json",
            "◐ Instalando dependencias con pnpm · +49 packages",
            "⚠ service_key está vacío",
            "  Complétalo en docs/mongo-config.json antes de guardar.",
        ];
        let segs = parse(&input);
        assert_eq!(segs.len(), 5);

        // Section CONFIGURACIÓN
        assert!(matches!(segs[0], Segment::Section(ref s) if s == "CONFIGURACIÓN"));

        // KeyValues con 3 pares
        assert!(matches!(segs[1], Segment::KeyValues(ref kv) if kv.len() == 3));
        if let Segment::KeyValues(kv) = &segs[1] {
            assert_eq!(kv[0], ("Puerto de dev".to_string(), "5182".to_string()));
            assert_eq!(kv[1], ("Puerto de preview".to_string(), "4329".to_string()));
            assert_eq!(kv[2], ("Prefijo de Tailwind".to_string(), "sms".to_string()));
        }

        // Section RESULTADO
        assert!(matches!(segs[2], Segment::Section(ref s) if s == "RESULTADO"));

        // Items: 3 items (Ok, Ok, Progress)
        assert!(matches!(segs[3], Segment::Items(ref items) if items.len() == 3));
        if let Segment::Items(items) = &segs[3] {
            assert_eq!(items[0].status, ItemStatus::Ok);
            assert_eq!(items[0].text, "Archivos creados en ../haddacloud-mfe-sms");
            assert_eq!(items[0].line, 5);
            assert_eq!(items[1].status, ItemStatus::Ok);
            assert_eq!(items[1].text, "Configuración de Mongo → docs/mongo-config.json");
            assert_eq!(items[1].line, 6);
            assert_eq!(items[2].status, ItemStatus::Progress);
            assert_eq!(items[2].text, "Instalando dependencias con pnpm · +49 packages");
            assert_eq!(items[2].line, 7);
        }

        // Warning con 1 detail
        assert!(matches!(segs[4], Segment::Warning { ref title, ref detail } if title == "service_key está vacío" && detail.len() == 1));
        if let Segment::Warning { title, detail } = &segs[4] {
            assert_eq!(title, "service_key está vacío");
            assert_eq!(detail[0], "Complétalo en docs/mongo-config.json antes de guardar.");
        }

        assert!(is_structured(&segs));
    }

    #[test]
    fn test_ls_output_solo_text() {
        let input = [
            "archivo1.txt",
            "archivo2.rs",
            "directorio/",
            "README.md",
        ];
        let segs = parse(&input);
        assert_eq!(segs.len(), 1);
        assert!(matches!(segs[0], Segment::Text(ref r) if r.start == 0 && r.end == 4));
        assert!(!is_structured(&segs));
    }

    #[test]
    fn test_una_sola_linea_clave_valor_es_text() {
        let input = ["clave: valor"];
        let segs = parse(&input);
        assert_eq!(segs.len(), 1);
        assert!(matches!(segs[0], Segment::Text(ref r) if r.start == 0 && r.end == 1));
        assert!(!is_structured(&segs));
    }

    #[test]
    fn test_url_y_timestamp_no_son_keyvalues() {
        let input = [
            "https://x.com: algo",
            "12:30:01 compiló",
            "clave: valor",
            "otra: cosa",
        ];
        let segs = parse(&input);
        // Las dos primeras no son KV, las dos últimas sí forman KeyValues (2+ consecutivas)
        // Pero la primera línea "https://x.com: algo" tiene '://' en la clave -> no es KV
        // "12:30:01 compiló" clave empieza con dígito -> no es KV
        // "clave: valor" y "otra: cosa" SÍ son KV válidas y consecutivas
        assert!(segs.iter().any(|s| matches!(s, Segment::KeyValues(kv) if kv.len() == 2)));
        // Las dos primeras deben ser Text
        let text_count = segs.iter().filter(|s| matches!(s, Segment::Text(_))).count();
        assert!(text_count >= 1);
    }

    #[test]
    fn test_multibyte_emoji_no_panic() {
        let input = [
            "✓ Éxito con emoji 🎉",
            "◐ Progreso con 🚀 cohete",
            "⚠ Aviso con ⚡ rayo",
            "Sección CON ACENTOS Y Ñ",
            "clave: valor con 😀 emoji",
            "otra: cosa",
        ];
        let segs = parse(&input);
        // No debe hacer panic
        assert!(!segs.is_empty());
        assert!(is_structured(&segs));
    }

    #[test]
    fn test_warning_minuscula_dos_puntos() {
        let input = ["warning: unused variable"];
        let segs = parse(&input);
        assert_eq!(segs.len(), 1);
        assert!(matches!(segs[0], Segment::Warning { ref title, ref detail } if title == "unused variable" && detail.is_empty()));
        assert!(is_structured(&segs));
    }

    #[test]
    fn test_warning_con_detalle_indentado() {
        let input = [
            "⚠ Algo falló",
            "  Detalle línea 1",
            "  Detalle línea 2",
            "siguiente",
        ];
        let segs = parse(&input);
        assert_eq!(segs.len(), 2);
        if let Segment::Warning { title, detail } = &segs[0] {
            assert_eq!(title, "Algo falló");
            assert_eq!(detail.len(), 2);
            assert_eq!(detail[0], "Detalle línea 1");
            assert_eq!(detail[1], "Detalle línea 2");
        } else {
            panic!("primer segmento debe ser Warning");
        }
    }

    #[test]
    fn test_section_termina_en_dos_puntos() {
        let input = [
            "Configuración:",
            "  clave: valor",
            "otra: cosa",
        ];
        let segs = parse(&input);
        // "Configuración:" es Section, las dos siguientes son KeyValues
        assert_eq!(segs.len(), 2);
        assert!(matches!(segs[0], Segment::Section(ref s) if s == "Configuración"));
        assert!(matches!(segs[1], Segment::KeyValues(ref kv) if kv.len() == 2));
    }

    #[test]
    fn test_items_consecutivos_se_agrupan() {
        let input = [
            "✓ Primero",
            "✗ Segundo",
            "◐ Tercero",
            "algo más",
        ];
        let segs = parse(&input);
        assert_eq!(segs.len(), 2);
        assert!(matches!(segs[0], Segment::Items(ref items) if items.len() == 3));
        assert!(matches!(segs[1], Segment::Text(_)));
    }

    #[test]
    fn test_vacio_entre_segmentos_se_descarta() {
        let input = [
            "SECCIÓN",
            "",
            "clave: valor",
            "otra: cosa",
            "",
            "✓ item",
        ];
        let segs = parse(&input);
        // No deben aparecer Text vacíos entre segmentos
        let text_segments: Vec<_> = segs.iter().filter(|s| matches!(s, Segment::Text(_))).collect();
        assert_eq!(text_segments.len(), 0);
        assert_eq!(segs.len(), 3);
    }

    #[test]
    fn test_valor_vacio_dentro_de_grupo_es_keyvalue() {
        let input = ["a: 1", "service_key (Mongo):", "b: 2"];
        let segs = parse(&input);
        assert_eq!(segs.len(), 1);
        if let Segment::KeyValues(kv) = &segs[0] {
            assert_eq!(kv.len(), 3);
            assert_eq!(kv[1], ("service_key (Mongo)".to_string(), String::new()));
        } else {
            panic!("debe ser KeyValues");
        }
    }

    #[test]
    fn test_par_vacio_aislado_no_es_keyvalue() {
        let segs = parse(&["a: 1", "b:"]);
        assert!(!segs.iter().any(|s| matches!(s, Segment::KeyValues(_))));
        let segs = parse(&["a: 1", "b: 2", "c:"]);
        assert!(matches!(segs[0], Segment::KeyValues(ref kv) if kv.len() == 2));
    }

    #[test]
    fn test_hint_una_linea() {
        let segs = parse(&["pnpm 11.20.0 → 12.26.0 disponible"]);
        assert_eq!(segs, vec![Segment::Hint { text: "pnpm 11.20.0 → 12.26.0 disponible".into(), command: None }]);
        let segs = parse(&["Update available 1.2.3 → 1.3.0"]);
        assert_eq!(segs, vec![Segment::Hint { text: "Update available 1.2.3 → 1.3.0".into(), command: None }]);
    }

    #[test]
    fn test_hint_npm_notice_con_comando_en_linea_siguiente() {
        let input = [
            "npm notice New minor version of npm available! 10.1.0 -> 10.8.0",
            "npm notice Run \"npm install -g npm@10.8.0\" to update",
        ];
        let segs = parse(&input);
        assert_eq!(segs, vec![Segment::Hint {
            text: "New minor version of npm available! 10.1.0 -> 10.8.0".into(),
            command: Some("npm install -g npm@10.8.0".into()),
        }]);
    }

    #[test]
    fn test_hint_comando_en_la_misma_linea() {
        let segs = parse(&["Update 1.0.0 -> 1.1.0, Run `foo upgrade` now"]);
        assert!(matches!(&segs[0], Segment::Hint { command: Some(c), .. } if c == "foo upgrade"));
    }

    #[test]
    fn test_hint_ejecuta_y_linea_solo_comando() {
        let segs = parse(&["pnpm 11.20.0 → 12.26.0 disponible", "Ejecuta \"pnpm self-update\" para actualizar"]);
        assert_eq!(segs.len(), 1);
        assert!(matches!(&segs[0], Segment::Hint { command: Some(c), .. } if c == "pnpm self-update"));
        let segs = parse(&["pnpm 11.20.0 → 12.26.0 disponible", "pnpm self-update"]);
        assert_eq!(segs.len(), 1);
        assert!(matches!(&segs[0], Segment::Hint { command: Some(c), .. } if c == "pnpm self-update"));
    }

    #[test]
    fn test_salida_completa_demo_estructurado() {
        let input = [
            "CONFIGURACIÓN",
            "Puerto de dev: 5182",
            "Puerto de preview: 4329",
            "Prefijo de Tailwind: sms",
            "service_key (Mongo):",
            "loadingStage (Mongo): 2 (por defecto)",
            "",
            "RESULTADO",
            "✓ Archivos creados en ../haddacloud-mfe-cli/haddacloud-mfe-sms",
            "✓ Configuración de Mongo → docs/mongo-config.json",
            "✓ Manifiestos de Kubernetes → docs/k8s (dev y prod)",
            "◌ Instalando dependencias con pnpm · +49 packages",
            "",
            "⚠ service_key está vacío",
            "  Complétalo en docs/mongo-config.json antes de guardar el documento en Mongo.",
            "",
            "pnpm 11.20.0 → 12.26.0 disponible",
            "Ejecuta \"pnpm self-update\" para actualizar",
        ];
        let segs = parse(&input);
        assert_eq!(segs.len(), 6);
        assert!(matches!(segs[0], Segment::Section(ref s) if s == "CONFIGURACIÓN"));
        assert!(matches!(segs[1], Segment::KeyValues(ref kv) if kv.len() == 5 && kv[3].1.is_empty()));
        assert!(matches!(segs[2], Segment::Section(ref s) if s == "RESULTADO"));
        assert!(matches!(segs[3], Segment::Items(ref it) if it.len() == 4 && it[3].status == ItemStatus::Progress));
        assert!(matches!(segs[4], Segment::Warning { ref detail, .. } if detail.len() == 1));
        assert!(matches!(&segs[5], Segment::Hint { command: Some(c), .. } if c == "pnpm self-update"));
    }
}