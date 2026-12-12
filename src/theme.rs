//! Color themes.

use egui::Color32;

use crate::term::TColor;

#[path = "themes_extra.rs"]
mod themes_extra;

#[derive(Clone)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub background: Color32,
    pub foreground: Color32,
    pub accent: Color32,
    /// 16 ANSI colors: black, red, green, yellow, blue, magenta, cyan, white, then bright.
    pub ansi: [Color32; 16],
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn ansi(a: [u32; 16]) -> [Color32; 16] {
    let mut out = [Color32::BLACK; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = c(a[i]);
        i += 1;
    }
    out
}

/// Built-in themes (those that need a background picture are left out).
pub fn themes() -> Vec<Theme> {
    let mut all = vec![
        Theme {
            name: "Dark",
            dark: true,
            background: c(0x050505),
            foreground: c(0xffffff),
            accent: c(0x19aad8),
            ansi: ansi([
                0x616161, 0xff8272, 0xb4fa72, 0xfefdc2, 0xa5d5fe, 0xff8ffd, 0xd0d1fe, 0xf1f1f1,
                0x8e8e8e, 0xffc4bd, 0xd6fcb9, 0xfefdd5, 0xc1e3fe, 0xffb1fe, 0xe5e6fe, 0xfeffff,
            ]),
        },
        Theme {
            name: "Light",
            dark: false,
            background: c(0xffffff),
            foreground: c(0x000000),
            accent: c(0x00c2ff),
            ansi: ansi([
                0x212121, 0xc30771, 0x10a778, 0xa89c14, 0x008ec4, 0x523c79, 0x20a5ba, 0xe0e0e0,
                0x212121, 0xfb007a, 0x5fd7af, 0xf3e430, 0x20bbfc, 0x6855de, 0x4fb8cc, 0xf1f1f1,
            ]),
        },
        Theme {
            name: "Dracula",
            dark: true,
            background: c(0x282a36),
            foreground: c(0xf8f8f2),
            accent: c(0xff79c6),
            ansi: ansi([
                0x000000, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xbbbbbb,
                0x555555, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xcaa9fa, 0xff79c6, 0x8be9fd, 0xffffff,
            ]),
        },
        Theme {
            name: "Solarized Dark",
            dark: true,
            background: c(0x002b36),
            foreground: c(0x839496),
            accent: c(0xcb4b16),
            ansi: ansi([
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ]),
        },
        Theme {
            name: "Solarized Light",
            dark: false,
            background: c(0xfdf6e3),
            foreground: c(0x657b83),
            accent: c(0x66b5a9),
            ansi: ansi([
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ]),
        },
        Theme {
            name: "Gruvbox Dark",
            dark: true,
            background: c(0x282828),
            foreground: c(0xebdbb2),
            accent: c(0xfc802d),
            ansi: ansi([
                0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
                0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
            ]),
        },
        Theme {
            name: "Gruvbox Light",
            dark: false,
            background: c(0xfbf1c7),
            foreground: c(0x3c3836),
            accent: c(0xad3b14),
            ansi: ansi([
                0xfbf1c7, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0x7c6f64,
                0x928374, 0x9d0006, 0x79740e, 0xb57614, 0x076678, 0x8f3f71, 0x427b58, 0x3c3836,
            ]),
        },
        // Lust Noir (github.com/roydev-dw/lust-noir): colores terminal.* de su tema de
        // VS Code, con el verde de sus strings en lugar del azul petróleo original.
        Theme {
            name: "Lust Noir",
            dark: true,
            background: c(0x191724),
            foreground: c(0xe0def4),
            accent: c(0xebbcba),
            ansi: ansi([
                0x26233a, 0xeb6f92, 0x86d1ab, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
                0x908caa, 0xeb6f92, 0xa0dcbd, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
            ]),
        },
        // Voidwalker: tema propio de Void inspirado en la subclase de Vacío (Destiny 2).
        Theme {
            name: "Voidwalker",
            dark: true,
            background: c(0x07040c),
            foreground: c(0xe4def2),
            accent: c(0x9d7bff),
            ansi: ansi([
                0x2a2140, 0xff6b8e, 0x7eddb4, 0xf0c987, 0x7fa6ff, 0xb88cff, 0x86d4ee, 0xc9c2dc,
                0x5d5378, 0xff9ab3, 0xa6ebcd, 0xf7ddae, 0xa9c3ff, 0xd2b6ff, 0xb2e5f5, 0xf4f0fc,
            ]),
        },
    ];
    all.extend(themes_extra::extra_themes());
    all
}

/// Cuántos temas son propios de Void (los primeros de `themes()`); el resto viene de `themes_extra`.
pub fn own_count() -> usize {
    themes().len() - themes_extra::extra_themes().len()
}

pub fn by_name(name: &str) -> Theme {
    let all = themes();
    all.iter().find(|t| t.name == name).cloned().unwrap_or_else(|| all[0].clone())
}

/// Nombre visible en español. NO se guarda: `Theme.name` y settings.json
/// siguen usando los nombres originales en inglés. A los temas importados se
/// les traducen sólo los sufijos sueltos Dark/Light/Day; el resto es marca.
pub fn display_name(name: &str) -> String {
    match name {
        "Dark" => return "Oscuro".to_string(),
        "Light" => return "Claro".to_string(),
        "Solarized Dark" => return "Solarized oscuro".to_string(),
        "Solarized Light" => return "Solarized claro".to_string(),
        "Gruvbox Dark" => return "Gruvbox oscuro".to_string(),
        "Gruvbox Light" => return "Gruvbox claro".to_string(),
        "Dracula" => return "Dracula".to_string(),
        _ => {}
    }
    if let Some(base) = name.strip_suffix(" Dark") {
        format!("{base} oscuro")
    } else if let Some(base) = name.strip_suffix(" Light") {
        format!("{base} claro")
    } else if let Some(base) = name.strip_suffix(" Day") {
        format!("{base} día")
    } else {
        name.to_string()
    }
}

/// Mix `a` toward `b` by `t` (0..1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Luminancia relativa sRGB linealizada (WCAG 2.1).
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast_ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Asegura que el texto de un programa se distinga del fondo, como el
/// "minimum contrast" de iTerm2 / `minimumContrastRatio` de xterm.js.
///
/// Los programas con tema claro (por ejemplo Claude Code con `light-ansi`)
/// pintan el texto plano con ANSI negro: sobre un tema oscuro ese color es
/// casi el fondo. Si el contraste WCAG baja de `min_ratio`, se desplaza `fg`
/// hacia el extremo que más contraste da con `bg` —`theme_fg` si el fondo es
/// oscuro, `theme_bg` si es claro, o blanco/negro puro si con ésos no alcanza—
/// en pasos de 0.1, conservando el matiz todo lo posible.
/// `min_ratio <= 1.0` desactiva el ajuste.
pub fn ensure_contrast(
    fg: Color32,
    bg: Color32,
    min_ratio: f32,
    theme_fg: Color32,
    theme_bg: Color32,
) -> Color32 {
    if min_ratio <= 1.0 {
        return fg;
    }
    let lb = luminance(bg);
    if contrast_ratio(luminance(fg), lb) >= min_ratio {
        return fg;
    }
    let mut target = if lb < 0.5 { theme_fg } else { theme_bg };
    if contrast_ratio(luminance(target), lb) < min_ratio {
        let pure = if lb < 0.5 { Color32::WHITE } else { Color32::BLACK };
        if contrast_ratio(luminance(pure), lb) > contrast_ratio(luminance(target), lb) {
            target = pure;
        }
    }
    let mut out = fg;
    for step in 1..=10 {
        out = mix(fg, target, step as f32 / 10.0);
        if contrast_ratio(luminance(out), lb) >= min_ratio {
            break;
        }
    }
    out
}

/// Colores que se envían al programa por OSC 10/11/12/4.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    pub accent: Color32,
    pub ansi: [Color32; 16],
}

/// (tono en grados, saturación, luminosidad), con h/s/l en 0..1 salvo el tono.
fn rgb_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let l = (max + min) * 0.5;
    let s = if d < 1e-6 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = if d < 1e-6 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s, l)
}

fn hue_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs().rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Temas cuya interfaz se tiñe con el acento en vez del texto.
const ACCENT_CHROME: &[&str] = &["Voidwalker"];

impl Theme {
    pub fn palette(&self) -> Palette {
        Palette {
            background: self.background,
            foreground: self.foreground,
            accent: self.accent,
            ansi: self.ansi,
        }
    }

    /// Traduce un RGB fijo (truecolor de programas como Claude Code) a la
    /// paleta del tema. Los neutros se mapean por luminancia entre fondo y
    /// texto; los cromáticos al tono ANSI más cercano, con la variante bright
    /// cuando el original es claro (temas oscuros) u oscuro (temas claros).
    pub fn adapt_rgb(&self, r: u8, g: u8, b: u8, fg: bool) -> Color32 {
        let (h, s, l) = rgb_hsl(r, g, b);
        if s < 0.18 {
            // El extremo que equivale al fondo del tema se deja exacto.
            let background_extreme = if self.dark { l < 0.06 } else { l > 0.94 };
            if !fg && background_extreme {
                return self.background;
            }
            let t = if self.dark { l } else { 1.0 - l };
            return mix(self.background, self.foreground, t.clamp(0.0, 1.0));
        }
        let mut best = 4usize;
        let mut best_d = f32::MAX;
        for i in 1..=6usize {
            let (ah, _, _) = rgb_hsl(self.ansi[i].r(), self.ansi[i].g(), self.ansi[i].b());
            let d = hue_distance(h, ah);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        let bright = if self.dark { l > 0.6 } else { l < 0.4 };
        let chosen = self.ansi[if bright { best + 8 } else { best }];
        if fg { chosen } else { mix(self.background, chosen, 0.25) }
    }

    /// Igual que `color`, pero con adaptación opcional del truecolor y de los
    /// índices 16..255 del cubo xterm a la paleta del tema.
    pub fn color_adapted(&self, c: Option<TColor>, fg: bool, adapt: bool) -> Option<Color32> {
        match c {
            None => self.color(c, fg),
            Some(TColor::Idx(i)) if adapt && i >= 16 => {
                let col = self.indexed(i);
                Some(self.adapt_rgb(col.r(), col.g(), col.b(), fg))
            }
            Some(TColor::Idx(i)) => Some(self.indexed(i)),
            Some(TColor::Rgb(r, g, b)) if adapt => Some(self.adapt_rgb(r, g, b, fg)),
            Some(TColor::Rgb(r, g, b)) => Some(Color32::from_rgb(r, g, b)),
        }
    }

    /// Color hacia el que se mezcla el fondo para derivar la interfaz.
    fn chrome_ink(&self) -> Color32 {
        if ACCENT_CHROME.contains(&self.name) { self.accent } else { self.foreground }
    }

    /// Panels, tab bar, menus: a little lifted from the background.
    pub fn surface(&self) -> Color32 {
        // Dark themes need a stronger lift so panels read as distinct from
        // the terminal's near-black background (Dark: ~#1c1c1c on #050505).
        mix(self.background, self.chrome_ink(), if self.dark { 0.09 } else { 0.06 })
    }
    pub fn surface2(&self) -> Color32 {
        mix(self.background, self.chrome_ink(), 0.11)
    }
    pub fn border(&self) -> Color32 {
        mix(self.background, self.chrome_ink(), if self.dark { 0.15 } else { 0.16 })
    }
    pub fn muted(&self) -> Color32 {
        self.text_tint(mix(self.background, self.foreground, 0.55))
    }
    pub fn faint(&self) -> Color32 {
        self.text_tint(mix(self.background, self.foreground, 0.35))
    }

    /// En los temas de `ACCENT_CHROME` el texto secundario toma un 25 % del
    /// acento (Voidwalker: #887CA7, 5.3:1 sobre el fondo); en el resto, intacto.
    fn text_tint(&self, c: Color32) -> Color32 {
        if ACCENT_CHROME.contains(&self.name) { mix(c, self.accent, 0.25) } else { c }
    }
    pub fn error(&self) -> Color32 {
        self.ansi[1]
    }
    pub fn success(&self) -> Color32 {
        self.ansi[2]
    }
    /// Ámbar/amarillo del tema: rutas de la tarjeta y avisos «en curso».
    pub fn warning(&self) -> Color32 {
        self.ansi[3]
    }
    pub fn selected_block(&self) -> Color32 {
        mix(self.background, self.accent, 0.12)
    }
    /// Fila seleccionada de una lista (CursorLine de Neovim): toda la fila,
    /// sin radio y con el acento del tema.
    pub fn cursorline(&self) -> Color32 {
        mix(self.background, self.accent, 0.22)
    }
    /// Fila señalada por el puntero, más tenue que `cursorline`.
    pub fn hoverline(&self) -> Color32 {
        mix(self.background, self.foreground, 0.05)
    }
    pub fn error_block(&self) -> Color32 {
        mix(self.background, self.error(), 0.10)
    }

    pub fn color(&self, c: Option<TColor>, fg: bool) -> Option<Color32> {
        match c {
            None => {
                if fg {
                    Some(self.foreground)
                } else {
                    None
                }
            }
            Some(TColor::Idx(i)) => Some(self.indexed(i)),
            Some(TColor::Rgb(r, g, b)) => Some(Color32::from_rgb(r, g, b)),
        }
    }

    pub fn indexed(&self, i: u8) -> Color32 {
        match i {
            0..=15 => self.ansi[i as usize],
            16..=231 => {
                let v = i - 16;
                let step = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
                Color32::from_rgb(step(v / 36), step((v / 6) % 6), step(v % 6))
            }
            _ => {
                let g = 8 + (i - 232) * 10;
                Color32::from_rgb(g, g, g)
            }
        }
    }

    pub fn visuals(&self) -> egui::Visuals {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = self.background;
        v.window_fill = self.surface();
        v.extreme_bg_color = self.surface();
        v.faint_bg_color = self.surface();
        v.window_stroke = egui::Stroke::new(1.0, self.border());
        v.override_text_color = Some(self.foreground);
        v.selection.bg_fill = mix(self.background, self.accent, 0.45);
        v.selection.stroke = egui::Stroke::new(1.0, self.foreground);
        v.hyperlink_color = self.accent;
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, self.border());
        v.widgets.inactive.bg_fill = self.surface2();
        v.widgets.inactive.weak_bg_fill = self.surface2();
        v.widgets.hovered.bg_fill = mix(self.surface2(), self.foreground, 0.08);
        v.widgets.hovered.weak_bg_fill = mix(self.surface2(), self.foreground, 0.08);
        v.widgets.active.bg_fill = mix(self.background, self.accent, 0.5);
        v.widgets.active.weak_bg_fill = mix(self.background, self.accent, 0.5);
        v.text_cursor.stroke = egui::Stroke::new(2.0, self.accent);
        // Estilo plano Neovim: ventanas y menús casi rectas, sombra mínima y
        // widgets con esquinas de 2 px. Sin esto egui dibuja paneles "de app"
        // con rounding y sombras grandes que rompen el look de terminal.
        v.window_corner_radius = egui::CornerRadius::same(4);
        // Popups y tooltips (Frame::popup): esquinas redondeadas, superficie
        // elevada sobre los paneles y borde sutil; el padding sale de
        // `popup_style` (spacing.menu_margin).
        v.menu_corner_radius = egui::CornerRadius::same(6);
        v.window_fill = mix(self.background, self.chrome_ink(), if self.dark { 0.14 } else { 0.03 });
        v.window_stroke = egui::Stroke::new(1.0, self.border());
        let small_shadow = egui::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: Color32::from_black_alpha(60),
        };
        v.window_shadow = small_shadow;
        v.popup_shadow = egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = egui::CornerRadius::same(2);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn ratio(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn el_tema_void_existe_y_su_texto_es_legible() {
        let th = by_name("Voidwalker");
        assert_eq!(th.name, "Voidwalker");
        assert!(ratio(th.foreground, th.background) >= 4.5);
        assert!(ratio(th.accent, th.background) >= 4.5);
    }

    #[test]
    fn la_interfaz_de_void_se_tiñe_con_el_acento() {
        let th = by_name("Voidwalker");
        assert_eq!(th.surface(), mix(th.background, th.accent, 0.09));
        assert!(ratio(th.foreground, th.surface()) >= 4.5);
        assert!(ratio(th.foreground, th.surface2()) >= 4.5);
        let dark = by_name("Dark");
        assert_eq!(dark.surface(), mix(dark.background, dark.foreground, 0.09));
    }

    #[test]
    fn asegura_contraste_del_texto_plano_de_claude() {
        let th = by_name("TokyoNight");
        // ANSI negro (0), negro bright (8) y truecolor adaptado parecido al fondo.
        for c in [th.ansi[0], th.ansi[8], c(0x282638)] {
            assert!(ratio(c, th.background) < 4.5, "el caso de prueba ya era legible: {c:?}");
            let out = ensure_contrast(c, th.background, 4.5, th.foreground, th.background);
            assert!(
                ratio(out, th.background) >= 4.5,
                "contraste insuficiente: {:?} sobre {:?} -> {:?} ({})",
                c, th.background, out, ratio(out, th.background)
            );
        }
        // Con el ajuste desactivado el color queda intacto.
        assert_eq!(ensure_contrast(th.ansi[0], th.background, 1.0, th.foreground, th.background), th.ansi[0]);
    }

    #[test]
    fn no_cambia_colores_que_ya_son_legibles() {
        let th = by_name("TokyoNight");
        for c in [th.foreground, th.ansi[1], th.ansi[4]] {
            assert!(ratio(c, th.background) >= 4.5, "caso de prueba inválido: {c:?}");
            assert_eq!(ensure_contrast(c, th.background, 4.5, th.foreground, th.background), c);
        }
        // En tema claro un blanco sobre blanco se oscurece hacia el texto del tema.
        let claro = by_name("Light");
        let out = ensure_contrast(Color32::WHITE, claro.background, 4.5, claro.foreground, claro.background);
        assert!(ratio(out, claro.background) >= 4.5);
    }

    #[test]
    fn nombres_unicos_y_suficientes_temas() {
        let all = themes();
        let unique: HashSet<&str> = all.iter().map(|t| t.name).collect();
        assert_eq!(unique.len(), all.len(), "hay nombres de tema repetidos");
        assert!(all.len() >= 30, "se esperaban al menos 30 temas, hay {}", all.len());
    }

    #[test]
    fn temas_importados_tienen_contraste() {
        for t in themes_extra::extra_themes() {
            let diff = (luminance(t.foreground) - luminance(t.background)).abs();
            assert!(
                diff > 0.3,
                "{}: contraste insuficiente ({} <= 0.3)",
                t.name,
                diff
            );
        }
        assert!(!themes_extra::extra_themes().is_empty());
    }

    #[test]
    fn nombres_visibles_traducen_solo_sufijos() {
        assert_eq!(display_name("GitHub Dark"), "GitHub oscuro");
        assert_eq!(display_name("TokyoNight Day"), "TokyoNight día");
        assert_eq!(display_name("Nord Light"), "Nord claro");
        assert_eq!(display_name("Catppuccin Mocha"), "Catppuccin Mocha");
    }

    #[test]
    fn adapta_rgb_a_la_paleta_del_tema() {
        let th = by_name("Catppuccin Mocha");
        assert_eq!(th.adapt_rgb(255, 255, 255, true), th.foreground);
        let azul = th.adapt_rgb(0x7a, 0xa2, 0xf7, true);
        assert!(azul == th.ansi[4] || azul == th.ansi[12], "azul adaptado: {azul:?}");
        let rojo = th.adapt_rgb(255, 0, 0, true);
        assert!(rojo == th.ansi[1] || rojo == th.ansi[9], "rojo adaptado: {rojo:?}");
        let gris = th.adapt_rgb(0x37, 0x37, 0x37, false);
        let dist = |a: Color32, b: Color32| {
            let dr = a.r() as f32 - b.r() as f32;
            let dg = a.g() as f32 - b.g() as f32;
            let db = a.b() as f32 - b.b() as f32;
            (dr * dr + dg * dg + db * db).sqrt()
        };
        assert!(dist(gris, th.background) < 80.0, "gris de fondo: {gris:?}");
        assert_eq!(th.adapt_rgb(0, 0, 0, false), th.background);

        let claro = by_name("Light");
        assert_eq!(claro.adapt_rgb(0, 0, 0, true), claro.foreground);
        assert_eq!(claro.adapt_rgb(255, 255, 255, false), claro.background);
    }

    #[test]
    fn color_adapted_respeta_indices_y_flag() {
        let th = by_name("Dark");
        assert_eq!(th.color_adapted(Some(TColor::Idx(1)), true, true), Some(th.ansi[1]));
        assert_eq!(
            th.color_adapted(Some(TColor::Rgb(255, 255, 255)), true, false),
            Some(Color32::WHITE)
        );
        let cubo = th.color_adapted(Some(TColor::Idx(21)), true, true).unwrap();
        assert_ne!(cubo, th.indexed(21));
    }
}
