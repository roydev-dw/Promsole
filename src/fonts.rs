//! Fuentes de la interfaz: JetBrains Mono (SIL Open Font License 1.1) como
//! familia monospace principal — Terminal y UI comparten la misma fuente, como
//! en Neovim. Inter sigue registrada como proporcional (para respaldos y usos
//! puntuales), con las fuentes de egui de respaldo para emojis y símbolos.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, FontId};

/// JetBrains Mono regular: primera fuente de `FontFamily::Monospace`.
const JBM_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
/// JetBrains Mono bold: primera fuente de la familia nombrada `mono-bold`.
const JBM_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");
/// Inter regular: primera fuente de `FontFamily::Proportional`.
const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
/// Inter medium: usada por contadores y detalles destacados.
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
/// Inter semibold: usada por títulos (negrita real, sin simular).
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

const JBM_REGULAR_NAME: &str = "JetBrains Mono Regular";
const JBM_BOLD_NAME: &str = "JetBrains Mono Bold";
const MONO_BOLD_FAMILY: &str = "mono-bold";
const REGULAR: &str = "Inter Regular";
const MEDIUM: &str = "Inter Medium";
const SEMIBOLD: &str = "Inter SemiBold";
const MEDIUM_FAMILY: &str = "medium";
const SEMIBOLD_FAMILY: &str = "semibold";
const HACK: &str = "Hack";
/// Respaldos monocromáticos del sistema para ✻ ⏺ ⏵ ⎇ y otros símbolos.
const MENLO: &str = "Menlo";
const APPLE_SYMBOLS: &str = "Apple Symbols";
/// STIX Two Math cubre ⏺ y ⏵, que Menlo y Apple Symbols no tienen.
const STIX_MATH: &str = "STIX Two Math";
const EMOJI_FONTS: [&str; 3] = ["egui-icons", "NotoEmoji-Regular", "emoji-icon-font"];

/// `FontId` de la familia JetBrains Mono Bold (negrita de UI monoespaciada).
pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_BOLD_FAMILY.into()))
}

/// `FontId` de la familia Inter Medium.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM_FAMILY.into()))
}

/// `FontId` de la familia Inter SemiBold.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD_FAMILY.into()))
}

/// Agrega un respaldo del sistema detrás de la fuente principal y antes de
/// los emojis de egui. Si el archivo no existe (no macOS), no hace nada.
fn add_system_fallback(fonts: &mut FontDefinitions, name: &str, path: &str, index: u32) {
    if fonts.font_data.contains_key(name) {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else { return };
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    fonts.font_data.insert(name.to_string(), Arc::new(data));
    for family in [FontFamily::Monospace, FontFamily::Proportional] {
        let Some(chain) = fonts.families.get_mut(&family) else { continue };
        if chain.iter().any(|n| n == name) {
            continue;
        }
        let before_emoji = chain.iter().position(|n| EMOJI_FONTS.contains(&n.as_str())).unwrap_or(chain.len());
        let at = before_emoji.min(1).min(chain.len());
        chain.insert(at, name.to_string());
    }
}

/// Arma las definiciones: JetBrains Mono delante en Monospace, Inter delante
/// en Proportional, y las fuentes del sistema como respaldos antes de los emojis.
fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(JBM_REGULAR_NAME.into(), Arc::new(FontData::from_static(JBM_REGULAR)));
    fonts.font_data.insert(JBM_BOLD_NAME.into(), Arc::new(FontData::from_static(JBM_BOLD)));
    fonts.font_data.insert(REGULAR.into(), Arc::new(FontData::from_static(INTER_REGULAR)));
    fonts.font_data.insert(MEDIUM.into(), Arc::new(FontData::from_static(INTER_MEDIUM)));
    fonts.font_data.insert(SEMIBOLD.into(), Arc::new(FontData::from_static(INTER_SEMIBOLD)));

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.retain(|name| name != REGULAR);
    proportional.insert(0, REGULAR.into());

    // Menlo, Apple Symbols y STIX Two Math cubren símbolos que JBM, Hack e
    // Inter no tienen; van antes de los emojis para que ✻ o ⏺ no se pinten en
    // color ni como cuadros vacíos.
    add_system_fallback(&mut fonts, MENLO, "/System/Library/Fonts/Menlo.ttc", 0);
    add_system_fallback(&mut fonts, APPLE_SYMBOLS, "/System/Library/Fonts/Apple Symbols.ttf", 0);
    add_system_fallback(&mut fonts, STIX_MATH, "/System/Library/Fonts/Supplemental/STIXTwoMath.otf", 0);

    // Orden exacto de la familia monospace: JBM, Hack, respaldos del sistema,
    // y al final las fuentes de egui (emojis incluidos).
    let system = [MENLO, APPLE_SYMBOLS, STIX_MATH];
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.retain(|name| {
        name != JBM_REGULAR_NAME && name != JBM_BOLD_NAME && !system.contains(&name.as_str())
    });
    mono.insert(0, JBM_REGULAR_NAME.into());
    let after_hack = mono.iter().position(|n| n == HACK).map_or(0, |i| i + 1);
    for (i, name) in system.iter().enumerate() {
        if fonts.font_data.contains_key(*name) {
            mono.insert(after_hack + i, (*name).to_string());
        }
    }
    let mono_chain = mono.clone();

    // Las fuentes por defecto de egui quedan detrás como respaldo para
    // emojis, símbolos y caracteres que Inter no cubre.
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    for (name, family) in [
        (MEDIUM, FontFamily::Name(MEDIUM_FAMILY.into())),
        (SEMIBOLD, FontFamily::Name(SEMIBOLD_FAMILY.into())),
    ] {
        let mut chain = vec![name.into()];
        chain.extend(fallbacks.iter().cloned().filter(|n| n != name && n != REGULAR));
        fonts.families.insert(family, chain);
    }

    // Negrita monoespaciada: JBM Bold, JBM regular y los mismos respaldos que
    // la UI normal. Así los títulos no cambian de ancho de celda al ponerlos en
    // negrita.
    let mut bold_chain = vec![JBM_BOLD_NAME.to_string()];
    bold_chain.extend(mono_chain.into_iter().filter(|n| n != JBM_REGULAR_NAME));
    fonts.families.insert(FontFamily::Name(MONO_BOLD_FAMILY.into()), bold_chain);

    fonts
}

/// Instala JetBrains Mono e Inter en el contexto de egui. Se llama una sola
/// vez al crear la app.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_registers_inter_and_jetbrains_mono() {
        let defs = definitions();
        assert_eq!(defs.families[&FontFamily::Proportional][0], REGULAR);
        let mono = &defs.families[&FontFamily::Monospace];
        assert_eq!(mono[0], JBM_REGULAR_NAME);
        assert_eq!(mono[1], HACK);
        let bold = &defs.families[&FontFamily::Name(MONO_BOLD_FAMILY.into())];
        assert_eq!(bold[0], JBM_BOLD_NAME);
        for name in [JBM_REGULAR_NAME, JBM_BOLD_NAME, REGULAR, MEDIUM, SEMIBOLD] {
            assert!(defs.font_data.contains_key(name), "falta {name}");
        }
        assert_eq!(defs.families[&FontFamily::Name(MEDIUM_FAMILY.into())][0], MEDIUM);
        assert_eq!(defs.families[&FontFamily::Name(SEMIBOLD_FAMILY.into())][0], SEMIBOLD);
        assert_eq!(mono_bold(11.0).family, FontFamily::Name(MONO_BOLD_FAMILY.into()));
        assert_eq!(medium(11.0).family, FontFamily::Name(MEDIUM_FAMILY.into()));
        assert_eq!(semibold(13.0).family, FontFamily::Name(SEMIBOLD_FAMILY.into()));
    }

    #[test]
    fn respaldos_de_simbolos_van_antes_de_los_emojis() {
        let defs = definitions();
        if !std::path::Path::new("/System/Library/Fonts/Menlo.ttc").exists() {
            return; // no macOS: no se instalan respaldos del sistema
        }
        for family in [FontFamily::Monospace, FontFamily::Proportional] {
            let chain = &defs.families[&family];
            let menlo = chain.iter().position(|n| n == MENLO).expect("Menlo como respaldo");
            let symbols = chain.iter().position(|n| n == APPLE_SYMBOLS).expect("Apple Symbols como respaldo");
            let math = chain.iter().position(|n| n == STIX_MATH).expect("STIX Two Math como respaldo");
            let emoji = chain.iter().position(|n| n == "egui-icons").expect("emoji de egui");
            assert!(menlo < emoji && symbols < emoji && math < emoji, "familia {family:?}: {chain:?}");
            assert_eq!(chain.first().map(String::as_str), Some(if family == FontFamily::Monospace { JBM_REGULAR_NAME } else { REGULAR }));
        }
        assert_eq!(defs.font_data[MENLO].index, 0);
        assert!(defs.font_data[APPLE_SYMBOLS].bytes().len() > 1000);
    }
}
