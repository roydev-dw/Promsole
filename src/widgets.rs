//! Widgets compartidos: buscador tipo prompt, primitivas visuales Neovim
//! (flotantes, statusline tipo lualine, filas CursorLine) y utilidades de
//! dibujo. Todas las primitivas derivan sus colores del `Theme` de la app.

use std::borrow::Cow;

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, vec2};

use crate::app::App;
use crate::theme::{self, Theme};

/// Separación entre un elemento y su tooltip.
pub const TIP_GAP: f32 = 6.0;

/// Tooltips de la app: mismo marco global (esquinas, padding, borde y sombra
/// salen de `Theme::visuals`) y una separación uniforme del elemento.
pub trait TipExt {
    /// Tooltip normal (debajo o arriba del elemento, según haya sitio).
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self;
    /// Tooltip al costado del elemento: para chips pegados al input, donde
    /// arriba taparía lo que se está escribiendo.
    fn tip_beside(self, text: impl Into<egui::WidgetText>) -> Self;
}

static BESIDE_ALTS: [egui::RectAlign; 2] = [egui::RectAlign::LEFT, egui::RectAlign::TOP];

fn show_tip(resp: &egui::Response, text: egui::WidgetText, beside: bool) {
    let mut tip = egui::Tooltip::for_enabled(resp).gap(TIP_GAP);
    if beside {
        tip.popup = tip.popup.align(egui::RectAlign::RIGHT).align_alternatives(&BESIDE_ALTS);
    }
    tip.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.add(egui::Label::new(text));
    });
}

impl TipExt for egui::Response {
    fn tip(self, text: impl Into<egui::WidgetText>) -> Self {
        show_tip(&self, text.into(), false);
        self
    }
    fn tip_beside(self, text: impl Into<egui::WidgetText>) -> Self {
        show_tip(&self, text.into(), true);
        self
    }
}

/// Tecla modifiers en el sistema actual: símbolos en macOS, texto en los demás.
pub fn cmd_key() -> &'static str {
    if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" }
}

pub fn alt_key() -> &'static str {
    if cfg!(target_os = "macos") { "⌥" } else { "Alt+" }
}

pub fn shift_key() -> &'static str {
    if cfg!(target_os = "macos") { "⇧" } else { "Shift+" }
}

/// Adapta un atajo escrito con los símbolos de macOS al sistema actual.
/// En macOS devuelve el texto original sin asignar; en los demás traduce los
/// modificadores a `Ctrl+` / `Alt+` / `Shift+`, evitando `++` duplicados.
pub fn shortcut_label(s: &str) -> Cow<'_, str> {
    shortcut_label_with(s, cfg!(target_os = "macos"))
}

/// Versión pura (sin depender del SO de compilación) para poder probarla
/// tanto con `mac = true` como con `mac = false`.
fn shortcut_label_with(s: &str, mac: bool) -> Cow<'_, str> {
    if mac || !s.chars().any(|c| matches!(c, '⌘' | '⌥' | '⇧' | '⌃')) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut plus = false; // el último carácter escrito fue un '+' final de modificador
    for ch in s.chars() {
        let modifier = match ch {
            '⌘' | '⌃' => Some("Ctrl+"),
            '⌥' => Some("Alt+"),
            '⇧' => Some("Shift+"),
            _ => None,
        };
        if let Some(name) = modifier {
            out.push_str(name);
            plus = true;
        } else if ch == '+' {
            if !plus {
                out.push('+');
            }
            plus = true;
        } else {
            out.push(ch);
            plus = false;
        }
    }
    Cow::Owned(out)
}

/// Área clickeable de la × de cierre (pestañas y paneles divididos).
pub const CLOSE_SIZE: f32 = 24.0;

/// × centrada en la esquina superior derecha, a 8 px de los bordes.
pub fn close_rect(card: Rect) -> Rect {
    Rect::from_center_size(
        egui::pos2(card.right() - 8.0 - CLOSE_SIZE / 2.0, card.top() + 8.0 + CLOSE_SIZE / 2.0),
        vec2(CLOSE_SIZE, CLOSE_SIZE),
    )
}

/// Margen entre el borde derecho de la × de una tarjeta de la barra lateral y
/// el borde derecho de la tarjeta.
pub const CLOSE_INSET: f32 = 8.0;

/// × de tarjeta de la barra lateral: su borde derecho queda a `CLOSE_INSET`
/// del borde de la tarjeta y se centra en la línea `cy` del título.
pub fn close_rect_at(card: Rect, cy: f32) -> Rect {
    Rect::from_center_size(
        egui::pos2(card.right() - CLOSE_INSET - CLOSE_SIZE / 2.0, cy),
        vec2(CLOSE_SIZE, CLOSE_SIZE),
    )
}

/// Dibuja la × con dos líneas de 10 px y trazo 1.6 (sin glifo de fuente).
pub fn paint_close(p: &egui::Painter, r: Rect, th: &Theme, hovered: bool) {
    if hovered {
        p.rect_filled(r, crate::icons::BTN_RADIUS, theme::mix(th.surface(), th.foreground, 0.12));
    }
    let c = if hovered { th.foreground } else { th.muted() };
    crate::icons::close(p, r, c);
}

/// Alto del campo de búsqueda, compartido por barra lateral, configuración y popups.
pub const SEARCH_H: f32 = 28.0;
/// Prompt: 2 px de holgura + `❯` en la fuente de la terminal + holgura.
pub const SEARCH_TEXT_X: f32 = 18.0;

/// Buscador tipo prompt de Telescope: prefijo `❯` (el de la línea de comandos) en acento, texto y una
/// línea inferior fina; sin fondo redondeado. La firma es la de siempre.
pub fn search_field(
    ui: &mut egui::Ui,
    app: &App,
    id: egui::Id,
    text: &mut String,
    placeholder: &str,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(40.0), SEARCH_H), Sense::hover());
    search_field_at(ui, app, id, text, placeholder, rect)
}

/// Variante con rectángulo impuesto, para los sitios que ya han reservado
/// el espacio (barra lateral con botones a la derecha, popups con separador).
pub fn search_field_at(
    ui: &mut egui::Ui,
    app: &App,
    id: egui::Id,
    text: &mut String,
    placeholder: &str,
    rect: Rect,
) -> egui::Response {
    search_field_core(ui, app, id, text, placeholder, rect, true)
}

/// Igual que `search_field_at` pero sin la regla inferior: la barra lateral
/// dibuja su propio divisor del ancho de las tarjetas.
pub fn search_field_bare(
    ui: &mut egui::Ui,
    app: &App,
    id: egui::Id,
    text: &mut String,
    placeholder: &str,
    rect: Rect,
) -> egui::Response {
    search_field_core(ui, app, id, text, placeholder, rect, false)
}

fn search_field_core(
    ui: &mut egui::Ui,
    app: &App,
    id: egui::Id,
    text: &mut String,
    placeholder: &str,
    rect: Rect,
    rule: bool,
) -> egui::Response {
    let th = &app.theme;
    let font = app.ui_font(0.0);
    let p = ui.painter();
    if rule {
        // Telescope: sin tarjeta, sólo el prompt y una regla inferior.
        p.text(
            egui::pos2(rect.left() - 1.0, rect.center().y),
            Align2::LEFT_CENTER,
            "❯",
            crate::fonts::mono_bold(app.settings.font_size),
            th.accent,
        );
    } else {
        let rect_icono = Rect::from_center_size(
            egui::pos2(rect.left() + 3.0, rect.center().y),
            vec2(crate::icons::GLYPH, crate::icons::GLYPH),
        );
        crate::icons::search(p, rect_icono, th.muted());
    }
    let resp = ui.put(
        rect,
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(placeholder).color(th.muted()).font(font.clone()))
            .font(font)
            .text_color(th.foreground)
            // En egui 0.37 `.margin()` se ignora con frame NONE: el padding
            // tiene que ir en el propio frame.
            .frame(
                egui::Frame::NONE.inner_margin(egui::Margin {
                    left: SEARCH_TEXT_X as i8,
                    right: 8,
                    top: 0,
                    bottom: 0,
                }),
            )
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .id(id),
    );
    // La regla usa el rectángulo REAL del campo (no el solicitado), así
    // termina exactamente donde termina el TextEdit.
    if rule {
        ui.painter().hline(resp.rect.x_range(), resp.rect.bottom() - 0.5, Stroke::new(1.0, nvim_border(th)));
    }
    resp
}

// ------------------------------------------------------------ Neovim F1

/// Borde de ventanas flotantes: el borde del tema teñido con el acento
/// (`border = "rounded"` con borde coloreado, como LazyVim).
pub fn nvim_border(th: &Theme) -> Color32 {
    theme::mix(th.border(), th.accent, 0.35)
}

/// Fondo de ventanas flotantes: levantado del background lo suficiente para
/// que la flotante se distinga del texto del terminal detrás del backdrop.
pub fn nvim_float_bg(th: &Theme) -> Color32 {
    theme::mix(th.background, th.foreground, if th.dark { 0.07 } else { 0.04 })
}

/// Sombra suave del conjunto de cajas de un flotante (CSS `box-shadow: 0 6px 18px`).
pub fn float_shadow(p: &egui::Painter, rect: Rect, radius: f32) {
    let shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    p.add(shadow.as_shape(rect, radius));
}

// ------------------------------- métrica compartida de los selectores flotantes
// Valores en píxeles lógicos. Todos los flotantes (Node, Directorios, Ramas,
// paleta, historial, autocompletado, temas y renombrar) usan estas constantes.

/// Padding del panel exterior respecto a las cajas (lados e inferior).
pub const FLOAT_PAD: f32 = 12.0;
/// Padding superior: el título se apoya en el borde de la caja y necesita
/// más aire con el borde del panel.
pub const FLOAT_PAD_TOP: f32 = 14.0;
/// Separación entre cajas (vertical y horizontal).
pub const FLOAT_GAP: f32 = 10.0;
/// Distancia mínima del panel a la statusline / al input.
pub const FLOAT_TO_STATUS_GAP: f32 = 10.0;
/// Hueco de fondo a cada lado de una etiqueta sobre el borde.
pub const FLOAT_LABEL_GAP: f32 = 8.0;
/// Distancia de las etiquetas (izquierda y derecha) a la esquina de la caja.
pub const FLOAT_LABEL_INSET: f32 = 16.0;
/// Holgura extra entre dos etiquetas del mismo borde (además de los 4 huecos
/// de fondo de 8 px: 2 por etiqueta).
pub const FLOAT_LABEL_SLACK: f32 = 16.0;
/// Padding interior horizontal de cada caja.
pub const FLOAT_INNER_PAD_X: f32 = 14.0;
/// Padding interior vertical de cada caja (también la primera fila).
pub const FLOAT_INNER_PAD_Y: f32 = 10.0;
/// Alto de fila = 1.7 × celda, con un mínimo de 26 px.
pub const FLOAT_ROW_SCALE: f32 = 1.7;
pub const FLOAT_ROW_MIN_H: f32 = 26.0;
/// Inset horizontal del resaltado de selección dentro de la caja.
pub const FLOAT_ROW_INSET: f32 = 6.0;
pub const FLOAT_ROW_RADIUS: f32 = 4.0;
/// Columnas de una fila: caret, icono y texto.
pub const FLOAT_CARET_INSET: f32 = 8.0;
pub const FLOAT_CARET_W: f32 = 10.0;
pub const FLOAT_CARET_GAP: f32 = 8.0;
pub const FLOAT_ICON_W: f32 = 14.0;
pub const FLOAT_ICON_GAP: f32 = 8.0;
/// Posiciones medidas desde el borde izquierdo de la caja (interior).
pub const FLOAT_CARET_X: f32 = FLOAT_ROW_INSET + FLOAT_CARET_INSET;
pub const FLOAT_ICON_CX: f32 = FLOAT_CARET_X + FLOAT_CARET_W + FLOAT_CARET_GAP + FLOAT_ICON_W / 2.0;
pub const FLOAT_TEXT_X: f32 = FLOAT_ICON_CX + FLOAT_ICON_W / 2.0 + FLOAT_ICON_GAP;
/// Prompt: acento a 14 px del borde, 8 px hasta la lupa y 8 px hasta el texto.
pub const FLOAT_PROMPT_ACCENT_X: f32 = 14.0;
pub const FLOAT_PROMPT_ACCENT_W: f32 = 2.0;
pub const FLOAT_PROMPT_ICON_GAP: f32 = 8.0;
pub const FLOAT_PROMPT_TEXT_GAP: f32 = 8.0;
/// Hueco entre el caret dibujado y el placeholder cuando el campo está vacío.
pub const FLOAT_PROMPT_HINT_GAP: f32 = 4.0;

/// Altura de la celda del terminal (para filas y prompt).
fn float_cell_h(ctx: &egui::Context, font: FontId) -> f32 {
    ctx.fonts_mut(|fonts| fonts.layout_no_wrap("M".to_string(), font, Color32::WHITE).size().y)
        .max(1.0)
}

/// Alto de fila compartido.
pub fn float_row_h(ctx: &egui::Context, app: &App) -> f32 {
    (float_cell_h(ctx, app.font()) * FLOAT_ROW_SCALE).max(FLOAT_ROW_MIN_H)
}

/// Alto de una línea del prompt.
pub fn float_line_h(ctx: &egui::Context, app: &App) -> f32 {
    float_cell_h(ctx, app.ui_font(0.0))
}

/// Alto de la caja Prompt: una línea + padding vertical interior.
pub fn float_prompt_box_h(ctx: &egui::Context, app: &App) -> f32 {
    float_line_h(ctx, app) + 2.0 * FLOAT_INNER_PAD_Y
}

/// Espacio que ocupan, además de las filas, el Prompt, el hueco y el panel.
/// Incluye el padding vertical de la caja Resultados: el alto total debe ser
/// `overhead + filas * row_h` para que `float_fit_rows` devuelva todas las
/// filas pedidas (sin redondeos que se coman una).
pub fn float_overhead(ctx: &egui::Context, app: &App) -> f32 {
    float_prompt_box_h(ctx, app) + FLOAT_GAP + FLOAT_PAD_TOP + FLOAT_PAD
        + 2.0 * FLOAT_INNER_PAD_Y
}

/// Espacio adicional de una caja sola (sin Prompt), como completado/renombrar.
pub const fn float_plain_overhead() -> f32 {
    FLOAT_PAD_TOP + FLOAT_PAD + 2.0 * FLOAT_INNER_PAD_Y
}

/// Número de filas enteras que caben en `available` sin sobrante. `available`
/// incluye el padding vertical de la caja, así que se descuenta antes de
/// dividir; el epsilon evita que un error de redondeo de coma flotante oculte
/// la última fila (`3` filas midiendo `2.9999999`).
pub fn float_fit_rows(available: f32, row_h: f32) -> usize {
    ((available - 2.0 * FLOAT_INNER_PAD_Y + 0.5) / row_h.max(1.0)).floor().max(0.0) as usize
}

/// Alto exacto de una caja de resultados: múltiplo de fila + 2 × padding.
pub const fn float_box_h(rows: usize, row_h: f32) -> f32 {
    rows as f32 * row_h + 2.0 * FLOAT_INNER_PAD_Y
}

/// Fondo + sombra del panel exterior de un flotante.
pub fn float_panel(p: &egui::Painter, th: &Theme, rect: Rect) {
    float_shadow(p, rect, 8.0);
    p.rect_filled(rect, 8.0, nvim_float_bg(th));
}

// ------------------- decisión pura de ubicación de las etiquetas del borde

/// Dónde va la etiqueta derecha de una caja flotante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RightLabelLayout {
    /// `true`: arriba, junto al título; `false`: abajo, junto al pie.
    pub top: bool,
    /// Ancho máximo de la etiqueta derecha. Si es menor que su ancho natural
    /// se trunca con "…"; 0 significa que no se dibuja.
    pub max_width: f32,
}

/// Ancho que necesitan dos etiquetas del mismo borde: inset + 2 huecos por
/// etiqueta + holgura, además del texto.
const fn label_pair_width(left: f32, right: f32) -> f32 {
    left + right + 2.0 * FLOAT_LABEL_INSET + 4.0 * FLOAT_LABEL_GAP + FLOAT_LABEL_SLACK
}

/// Decisión pura de dónde dibujar cada etiqueta, dados sus anchos medidos.
/// La derecha va arriba si caben título y nota; si no, va abajo; si tampoco
/// cabe con el pie, se trunca al hueco restante. Nunca se superponen.
pub fn float_right_label_layout(
    left_w: f32,
    right_w: f32,
    footer_w: f32,
    box_w: f32,
) -> RightLabelLayout {
    if right_w <= 0.0 {
        return RightLabelLayout { top: true, max_width: 0.0 };
    }
    if label_pair_width(left_w, right_w) <= box_w {
        return RightLabelLayout { top: true, max_width: right_w };
    }
    if label_pair_width(footer_w, right_w) <= box_w {
        return RightLabelLayout { top: false, max_width: right_w };
    }
    RightLabelLayout {
        top: false,
        max_width: (box_w - label_pair_width(footer_w, 0.0)).max(0.0),
    }
}

/// Ancho mínimo de una caja para que título y nota quepan en el borde superior.
/// Lo usa el llamador para ensanchar el popup antes de reservar el Area.
pub fn float_labels_width(ctx: &egui::Context, app: &App, left: &str, right: &str) -> f32 {
    let width = |text: &str, font: FontId| {
        ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_string(), font, Color32::WHITE).size().x)
    };
    label_pair_width(width(left, app.ui_bold(0.0)), width(right, app.ui_font(-1.0)))
}

/// Corta una cadena por la derecha, conservando el inicio y añadiendo "…".
/// Lo usan las etiquetas de los bordes y las filas de los selectores.
pub fn truncate_right(p: &egui::Painter, text: &str, font: FontId, color: Color32, max: f32) -> String {
    let fits = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), color).size().x <= max;
    if fits(text) {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        let candidate = format!("{out}{c}…");
        if !fits(&candidate) {
            break;
        }
        out.push(c);
    }
    format!("{out}…")
}

/// Etiqueta incrustada en un borde: 16 px desde la esquina y 8 px de hueco
/// a cada lado (el fondo del panel tapa el trazo del borde).
fn float_label(
    p: &egui::Painter,
    bg: Color32,
    x: f32,
    y: f32,
    text: &str,
    font: FontId,
    color: Color32,
    right: bool,
) {
    let size = p.layout_no_wrap(text.to_string(), font.clone(), color).size();
    let left = if right { x - size.x } else { x };
    p.rect_filled(
        Rect::from_min_max(
            egui::pos2(left - FLOAT_LABEL_GAP, y - 2.0),
            egui::pos2(left + size.x + FLOAT_LABEL_GAP, y + 2.0),
        ),
        0.0,
        bg,
    );
    p.text(
        egui::pos2(x, y),
        if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER },
        text,
        font,
        color,
    );
}

/// Dibuja una caja flotante con borde, título incrustado a la izquierda,
/// etiqueta opcional a la derecha y pie opcional en el borde inferior.
/// Devuelve el rect interior (padding fijo de 14 × 10 px).
pub fn float_frame_ex(
    ui: &mut egui::Ui,
    app: &App,
    rect: Rect,
    title_left: Option<(&str, Color32)>,
    title_right: Option<(&str, Color32)>,
    footer: Option<&str>,
    focused: bool,
) -> Rect {
    let th = &app.theme;
    let p = ui.painter();
    let bg = nvim_float_bg(th);
    p.rect_filled(rect, 6.0, bg);
    p.rect_stroke(
        rect,
        6.0,
        Stroke::new(
            1.0,
            if focused { th.accent } else { theme::mix(th.border(), th.accent, 0.5) },
        ),
        StrokeKind::Inside,
    );
    // Medimos las tres etiquetas ANTES de dibujar: si el título y la nota no
    // caben juntos arriba, la nota baja al borde inferior (o se trunca).
    let title_font = app.ui_bold(0.0);
    let label_font = app.ui_font(-1.0);
    let text_w = |text: &str, font: &FontId| {
        p.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x
    };
    let layout = float_right_label_layout(
        title_left.map_or(0.0, |(t, _)| text_w(t, &title_font)),
        title_right.map_or(0.0, |(t, _)| text_w(t, &label_font)),
        footer.map_or(0.0, |f| text_w(f, &label_font)),
        rect.width(),
    );
    if let Some((title, color)) = title_left.filter(|(t, _)| !t.is_empty()) {
        float_label(
            p, bg, rect.left() + FLOAT_LABEL_INSET, rect.top(), title,
            title_font, color, false,
        );
    }
    if let Some((label, color)) = title_right.filter(|(t, _)| !t.is_empty()) {
        let ellipsis_w = text_w("…", &label_font);
        if layout.max_width >= ellipsis_w {
            let shown = truncate_right(p, label, label_font.clone(), color, layout.max_width);
            float_label(
                p, bg, rect.right() - FLOAT_LABEL_INSET,
                if layout.top { rect.top() } else { rect.bottom() },
                &shown, label_font.clone(), color, true,
            );
        }
    }
    if let Some(footer) = footer.filter(|t| !t.is_empty()) {
        float_label(
            p, bg, rect.left() + FLOAT_LABEL_INSET, rect.bottom(), footer,
            label_font, th.muted(), false,
        );
    }
    Rect::from_min_max(
        rect.min + vec2(FLOAT_INNER_PAD_X, FLOAT_INNER_PAD_Y),
        rect.max - vec2(FLOAT_INNER_PAD_X, FLOAT_INNER_PAD_Y),
    )
}

/// Variante simple: título en acento a la izquierda, sin etiquetas.
pub fn float_frame(
    ui: &mut egui::Ui,
    app: &App,
    rect: Rect,
    title: Option<&str>,
    focused: bool,
) -> Rect {
    let color = app.theme.accent;
    float_frame_ex(ui, app, rect, title.map(|t| (t, color)), None, None, focused)
}

/// Fondo de fila de los selectores: resaltado con 6 px de inset y radio 4.
pub fn float_row_bg(p: &egui::Painter, app: &App, rect: Rect, selected: bool, hovered: bool) {
    let th = &app.theme;
    let fill = if selected {
        th.cursorline()
    } else if hovered {
        th.hoverline()
    } else {
        return;
    };
    let inset = Rect::from_min_max(
        rect.min + vec2(FLOAT_ROW_INSET, 0.0),
        rect.max - vec2(FLOAT_ROW_INSET, 0.0),
    );
    p.rect_filled(inset, FLOAT_ROW_RADIUS, fill);
}

/// Forma de un segmento de la statusline: sin flechas ni triángulos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sep {
    /// Texto sobre el fondo de la statusline, sin realce.
    None,
    /// Píldora redondeada del color del segmento.
    Pill,
}

/// Radio de las píldoras de la statusline, en puntos lógicos.
pub const STATUS_PILL_RADIUS: f32 = 5.0;
/// Padding horizontal de las píldoras y margen vertical dentro de la fila.
pub const STATUS_PILL_PAD_X: f32 = 10.0;
pub const STATUS_PILL_MARGIN_Y: f32 = 4.0;

/// Dibuja un segmento de statusline en la fila `rect_y`, con el color de texto
/// `fg` y la tipografía de la UI. `Sep::Pill` pinta una píldora redondeada del
/// color `bg`, con 10 px de padding horizontal y 4 px de margen arriba y abajo;
/// `Sep::None` pinta sólo el texto. Nunca se dibuja un triángulo ni una punta.
/// Devuelve el rect del segmento.
pub fn statusline_segment(
    p: &egui::Painter,
    app: &App,
    x: &mut f32,
    rect_y: Rect,
    text: &str,
    bg: Color32,
    fg: Color32,
    sep: Sep,
) -> Rect {
    let cell = p.layout_no_wrap("M".to_string(), app.font(), fg).size().x;
    let font = app.ui_font(0.0);
    let text_w = p.layout_no_wrap(text.to_string(), font.clone(), fg).size().x;
    let pad_x = if sep == Sep::Pill { STATUS_PILL_PAD_X } else { cell };
    let r = Rect::from_min_max(
        egui::pos2(*x, rect_y.top()),
        egui::pos2(*x + text_w + 2.0 * pad_x, rect_y.bottom()),
    );
    if sep == Sep::Pill {
        let pill = Rect::from_min_max(
            egui::pos2(r.left(), rect_y.top() + STATUS_PILL_MARGIN_Y),
            egui::pos2(r.right(), rect_y.bottom() - STATUS_PILL_MARGIN_Y),
        );
        p.rect_filled(pill, STATUS_PILL_RADIUS, bg);
    }
    p.text(
        egui::pos2(r.left() + pad_x, rect_y.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        fg,
    );
    *x = r.right();
    r
}

/// Colores de las secciones a/b/c de una statusline tipo lualine: modo,
/// información principal y detalles secundarios.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusColors {
    pub mode_bg: Color32,
    pub mode_fg: Color32,
    pub b_bg: Color32,
    pub b_fg: Color32,
    pub c_bg: Color32,
    pub c_fg: Color32,
}

/// Colores de statusline derivados del tema: modo en acento (o azul ANSI en
/// temas claros), sección b sobre surface2 y sección c sobre surface.
pub fn statusline_colors(th: &Theme) -> StatusColors {
    StatusColors {
        mode_bg: if th.dark { th.accent } else { th.ansi[4] },
        mode_fg: th.background,
        b_bg: th.surface2(),
        b_fg: th.foreground,
        c_bg: th.surface(),
        c_fg: th.muted(),
    }
}

/// Separador vertical fino (`│` dibujado, sin depender de glifos) del color
/// de borde del tema.
pub fn vsep(p: &egui::Painter, x: f32, y0: f32, y1: f32, th: &Theme) {
    p.vline(x, egui::Rangef::new(y0, y1), Stroke::new(1.0, th.border()));
}

/// Fondo de fila de lista estilo Neovim: CursorLine si está seleccionada (todo
/// el ancho, sin radio) y un realce tenue si sólo está bajo el puntero.
pub fn nvim_row(p: &egui::Painter, app: &App, rect: Rect, selected: bool, hovered: bool) {
    let th = &app.theme;
    let fill = if selected {
        th.cursorline()
    } else if hovered {
        th.hoverline()
    } else {
        return;
    };
    p.rect_filled(rect, 0.0, fill);
}

/// Corta una cadena por la IZQUIERDA (conserva el final de las rutas).
pub fn truncate_left(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max: f32,
) -> String {
    if p.layout_no_wrap(text.to_string(), font.clone(), color).size().x <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for skip in 1..chars.len() {
        let s: String = std::iter::once('…').chain(chars[skip..].iter().copied()).collect();
        if p.layout_no_wrap(s.clone(), font.clone(), color).size().x <= max {
            return s;
        }
    }
    "…".to_string()
}

/// Luminancia relativa (sRGB linealizado) para decidir contraste.
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// Texto legible sobre un fondo: usa el foreground salvo que el contraste
/// baje de 3:1; entonces blanco o negro según la luminancia del fondo.
pub fn readable_on(bg: Color32, fg: Color32) -> Color32 {
    let lb = luminance(bg);
    let lf = luminance(fg);
    let ratio = (lf.max(lb) + 0.05) / (lf.min(lb) + 0.05);
    if ratio >= 3.0 {
        fg
    } else if lb < 0.5 {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn close_rect_at_deja_el_margen_a_la_derecha() {
        let card = Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(240.0, 66.0));
        let r = close_rect_at(card, 40.0);
        assert_eq!(card.right() - r.right(), CLOSE_INSET);
        assert_eq!(r.center().y, 40.0);
    }

    #[test]
    fn etiquetas_del_borde_nunca_se_superponen() {
        // Caja ancha: título y nota comparten el borde superior.
        let ancho = float_right_label_layout(60.0, 220.0, 0.0, 400.0);
        assert!(ancho.top);
        assert_eq!(ancho.max_width, 220.0);

        // Caja angosta sin pie: la nota baja completa al borde inferior.
        let angosta = float_right_label_layout(60.0, 220.0, 0.0, 300.0);
        assert!(!angosta.top);
        assert_eq!(angosta.max_width, 220.0);

        // Con pie: se trunca al hueco que queda, sin invadir el pie.
        let truncada = float_right_label_layout(60.0, 220.0, 120.0, 260.0);
        assert!(!truncada.top);
        assert!(truncada.max_width > 0.0 && truncada.max_width < 220.0);

        // Sin hueco ni para "…": no se dibuja.
        let oculta = float_right_label_layout(60.0, 220.0, 120.0, 100.0);
        assert!(!oculta.top);
        assert_eq!(oculta.max_width, 0.0);

        // Sin nota no hay nada que colocar.
        assert_eq!(float_right_label_layout(60.0, 0.0, 0.0, 100.0).max_width, 0.0);
    }

    #[test]
    fn listas_cortas_muestran_todas_las_filas() {
        let row_h = 27.2;
        let padding = 2.0 * FLOAT_INNER_PAD_Y;
        for rows in 1..=10 {
            let alto = rows as f32 * row_h + padding;
            assert_eq!(float_fit_rows(alto, row_h), rows, "{rows} filas");
            // Error de coma flotante al calcular el alto disponible.
            assert_eq!(float_fit_rows(alto - 0.001, row_h), rows, "{rows} filas");
        }
        assert_eq!(float_fit_rows(2.0 * row_h + padding, row_h), 2);
    }

    #[test]
    fn statusline_separa_secciones_y_colores_flotantes_del_tema() {
        for name in ["Dark", "Light", "Dracula"] {
            let th = theme::by_name(name);
            let c = statusline_colors(&th);
            // La sección a (modo) y la c (detalles) no pueden confundirse.
            assert_ne!(c.mode_bg, c.c_bg, "{name}: fondo de modo y de c iguales");
            assert_ne!(c.b_bg, c.c_bg, "{name}: fondos b y c iguales");
            assert_eq!(c.mode_fg, th.background);
            assert_eq!(c.b_fg, th.foreground);
            assert_eq!(c.c_fg, th.muted());
            // Flotantes: borde teñido de acento y fondo apenas levantado.
            assert_ne!(nvim_border(&th), th.border(), "{name}: borde sin teñir");
            assert_ne!(nvim_float_bg(&th), th.background, "{name}: fondo sin levantar");
            assert_ne!(th.cursorline(), th.hoverline(), "{name}: filas iguales");
        }
        assert_eq!(Sep::Pill, Sep::Pill);
        assert_ne!(Sep::Pill, Sep::None);
    }

    #[test]
    fn atajos_con_modificadores_de_mac_y_de_otros_sistemas() {
        // En macOS los textos dibujados no se tocan.
        for s in ["⌘P", "⌘⇧]", "⌘⌥⇧C", "⌃R", "⇧Enter", "Nueva pestaña (⌘T)"] {
            assert_eq!(shortcut_label_with(s, true), s, "mac: {s}");
        }

        // Fuera de macOS cada símbolo se convierte en su nombre de tecla.
        let casos = [
            ("⌘P", "Ctrl+P"),
            ("⌘⇧]", "Ctrl+Shift+]"),
            ("⌘⌥⇧C", "Ctrl+Alt+Shift+C"),
            ("⌃⇧←", "Ctrl+Shift+←"),
            ("⌃R", "Ctrl+R"),
            ("⇧Enter", "Shift+Enter"),
            ("⌘1…⌘8 / ⌘9", "Ctrl+1…Ctrl+8 / Ctrl+9"),
            ("Nueva pestaña (⌘T)", "Nueva pestaña (Ctrl+T)"),
            ("⌘+", "Ctrl+"), // sin '++' duplicado
        ];
        for (s, esperado) in casos {
            assert_eq!(&*shortcut_label_with(s, false), esperado, "no mac: {s}");
        }

        // Sin modificadores, ni siquiera se asigna un String nuevo.
        assert!(matches!(shortcut_label_with("Esc cancelar", false), Cow::Borrowed(_)));
    }

    #[test]
    fn nombres_de_teclas_segun_el_sistema() {
        let mac = cfg!(target_os = "macos");
        assert_eq!(cmd_key(), if mac { "⌘" } else { "Ctrl+" });
        assert_eq!(alt_key(), if mac { "⌥" } else { "Alt+" });
        assert_eq!(shift_key(), if mac { "⇧" } else { "Shift+" });
    }
}
