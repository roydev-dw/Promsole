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
        '◐' | '◓' | '◑' | '◒'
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
    let trimmed = line.trim();
    if trimmed.is_empty() {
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
            if val.is_empty() || val.len() > 60 {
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
            if let Some(kv) = parse_key_value(lines[j]) {
                kv_pairs.push(kv);
                j += 1;
            } else {
                break;
            }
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
                is_warning_header(l).is_some()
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
}