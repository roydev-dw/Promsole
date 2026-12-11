//! Widgets compartidos: buscador tipo prompt, panel de flotantes estilo
//! tarjeta (como la barra lateral), statusline tipo lualine y utilidades de
//! dibujo. Todas las primitivas derivan sus colores del `Theme` de la app.

use std::borrow::Cow;

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, vec2};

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

// ------------------------------------------------------------ panel flotante

/// Borde de ventanas flotantes: el borde liso del tema, igual que las
/// tarjetas de la barra lateral (nada de bordes teñidos de acento).
pub fn nvim_border(th: &Theme) -> Color32 {
    th.border()
}

/// Fondo de ventanas flotantes: la misma superficie que la barra lateral, para
/// que un flotante se lea como una tarjeta grande sobre el terminal.
pub fn nvim_float_bg(th: &Theme) -> Color32 {
    th.surface()
}

/// Sombra suave del panel de un flotante (CSS `box-shadow: 0 6px 18px`).
pub fn float_shadow(p: &egui::Painter, rect: Rect, radius: f32) {
    let shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    p.add(shadow.as_shape(rect, radius));
}

// ------------------------------- métrica compartida de los flotantes
// Valores en píxeles lógicos. Todos los flotantes (Node, Directorios, Ramas,
// paleta, historial, autocompletado, temas y renombrar) usan estas constantes.
//
// REGLA DE COLUMNAS (medidas desde el borde izquierdo de una fila):
//   · 10 px (`FLOAT_INNER_PAD_X`): padding interior. El título de la cabecera,
//     el texto del pie y la etiqueta «Vista previa» arrancan aquí; el contador
//     de la cabecera y los atajos de las filas terminan 10 px antes del borde
//     derecho.
//   · 17 px (`FLOAT_ICON_CX`): centro de la columna del icono (carpeta, rama,
//     punto de estado…) y de la lupa del buscador.
//   · 32 px (`FLOAT_TEXT_X`): arranque del texto de las filas y del texto /
//     placeholder del buscador. Las listas sin iconos también usan 32 px, así
//     el texto de las filas y el del buscador quedan en la misma vertical.

/// Padding del panel: aire entre su borde y el contenido.
pub const FLOAT_PAD: f32 = 12.0;
/// Margen entre las filas y el separador vertical de la vista previa (la barra
/// de scroll cabe dentro de él) y padding de la vista previa tras el separador.
pub const FLOAT_COL_GAP: f32 = 8.0;
pub const FLOAT_PREVIEW_PAD: f32 = 12.0;
/// Separación entre las secciones del panel (cabecera, buscador, lista, pie).
pub const FLOAT_GAP: f32 = 8.0;
/// Distancia mínima del panel a la statusline / al input.
pub const FLOAT_TO_STATUS_GAP: f32 = 10.0;
/// Padding horizontal de la lista: desde aquí arrancan icono y texto de una
/// fila (medido desde el borde izquierdo de la fila).
pub const FLOAT_INNER_PAD_X: f32 = 10.0;
/// Padding vertical de la lista (antes de la primera fila y tras la última).
pub const FLOAT_INNER_PAD_Y: f32 = 6.0;
/// Aire vertical de la fila de cabecera.
pub const FLOAT_HEADER_PAD_Y: f32 = 2.0;
/// Aire vertical del buscador.
pub const FLOAT_SEARCH_PAD_Y: f32 = 7.0;
/// Aire vertical de la fila del pie.
pub const FLOAT_FOOTER_PAD_Y: f32 = 4.0;
/// Alto de fila = 1.7 × celda, con un mínimo de 26 px.
pub const FLOAT_ROW_SCALE: f32 = 1.7;
pub const FLOAT_ROW_MIN_H: f32 = 26.0;
/// Radio de una fila: el mismo de las tarjetas de la barra lateral.
pub const FLOAT_ROW_RADIUS: f32 = 6.0;
/// Columnas de una fila: icono y texto (sin caret de selección).
pub const FLOAT_ICON_W: f32 = 14.0;
pub const FLOAT_ICON_GAP: f32 = 8.0;
/// Centro de la columna del icono y arranque del texto, medidos desde el
/// borde izquierdo de la fila.
pub const FLOAT_ICON_CX: f32 = FLOAT_INNER_PAD_X + FLOAT_ICON_W / 2.0;
pub const FLOAT_TEXT_X: f32 = FLOAT_INNER_PAD_X + FLOAT_ICON_W + FLOAT_ICON_GAP;
/// Grosor del caret propio del buscador y del placeholder.
pub const FLOAT_PROMPT_ACCENT_W: f32 = 2.0;
/// Hueco entre el caret dibujado y el placeholder cuando el campo está vacío.
pub const FLOAT_PROMPT_HINT_GAP: f32 = 1.0;

/// Altura de la celda del terminal (para filas y prompt).
fn float_cell_h(ctx: &egui::Context, font: FontId) -> f32 {
    ctx.fonts_mut(|fonts| fonts.layout_no_wrap("M".to_string(), font, Color32::WHITE).size().y)
        .max(1.0)
}

/// Alto de fila compartido.
pub fn float_row_h(ctx: &egui::Context, app: &App) -> f32 {
    (float_cell_h(ctx, app.font()) * FLOAT_ROW_SCALE).max(FLOAT_ROW_MIN_H)
}

/// Alto de una línea de la UI.
pub fn float_line_h(ctx: &egui::Context, app: &App) -> f32 {
    float_cell_h(ctx, app.ui_font(0.0))
}

/// Alto de la fila de cabecera (título a la izquierda, contador a la derecha).
pub fn float_header_h(ctx: &egui::Context, app: &App) -> f32 {
    float_cell_h(ctx, app.ui_font(-1.0)) + 2.0 * FLOAT_HEADER_PAD_Y
}

/// Alto del área del buscador: una línea con su aire.
pub fn float_prompt_box_h(ctx: &egui::Context, app: &App) -> f32 {
    float_line_h(ctx, app) + 2.0 * FLOAT_SEARCH_PAD_Y
}

/// Alto de la fila del pie («↓ 8 más», ayudas).
pub fn float_footer_h(ctx: &egui::Context, app: &App) -> f32 {
    float_cell_h(ctx, app.ui_font(-1.0)) + 2.0 * FLOAT_FOOTER_PAD_Y
}

/// Espacio que ocupan, además de las filas, la cabecera, el buscador y el pie.
/// Incluye el padding vertical de la lista: el alto total del panel debe ser
/// `overhead + filas * row_h` para que `float_fit_rows` devuelva todas las
/// filas pedidas (sin redondeos que se coman una). Quien no enseñe pie achica
/// el panel en `GAP + float_footer_h` (no queda hueco bajo la última fila).
pub fn float_overhead(ctx: &egui::Context, app: &App) -> f32 {
    float_header_h(ctx, app)
        + float_prompt_box_h(ctx, app)
        + float_footer_h(ctx, app)
        + 3.0 * FLOAT_GAP
        + 2.0 * FLOAT_PAD
        + 2.0 * FLOAT_INNER_PAD_Y
}

/// Espacio adicional de un panel sin buscador (autocompletado): cabecera y
/// lista, sin pie.
pub fn float_plain_overhead(ctx: &egui::Context, app: &App) -> f32 {
    float_header_h(ctx, app) + FLOAT_GAP + 2.0 * FLOAT_INNER_PAD_Y + 2.0 * FLOAT_PAD
}

/// Alto de un panel sin lista (renombrar): cabecera, buscador y pie.
pub fn float_form_h(ctx: &egui::Context, app: &App) -> f32 {
    float_header_h(ctx, app)
        + float_prompt_box_h(ctx, app)
        + float_footer_h(ctx, app)
        + 2.0 * FLOAT_GAP
        + 2.0 * FLOAT_PAD
}

/// Número de filas enteras que caben en `available` sin sobrante. `available`
/// incluye el padding vertical de la lista, así que se descuenta antes de
/// dividir; el epsilon evita que un error de redondeo de coma flotante oculte
/// la última fila (`3` filas midiendo `2.9999999`).
pub fn float_fit_rows(available: f32, row_h: f32) -> usize {
    ((available - 2.0 * FLOAT_INNER_PAD_Y + 0.5) / row_h.max(1.0)).floor().max(0.0) as usize
}

/// Alto exacto del área de una lista: múltiplo de fila + 2 × padding.
pub const fn float_box_h(rows: usize, row_h: f32) -> f32 {
    rows as f32 * row_h + 2.0 * FLOAT_INNER_PAD_Y
}

/// Panel único de un flotante: superficie de la barra lateral, borde liso de
/// 1 px, radio 8 y la sombra suave de siempre. Sin cajas internas.
pub fn float_panel(p: &egui::Painter, th: &Theme, rect: Rect) {
    float_shadow(p, rect, 8.0);
    p.rect_filled(rect, 8.0, nvim_float_bg(th));
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, nvim_border(th)), StrokeKind::Inside);
}

/// Regla horizontal fina del color del borde (bajo el buscador y sobre el pie).
pub fn hsep(p: &egui::Painter, x0: f32, x1: f32, y: f32, th: &Theme) {
    p.hline(x0..=x1, y, Stroke::new(1.0, th.border()));
}

/// Ancho que puede ocupar el título de la cabecera si a su derecha van las
/// etiquetas (contador y nota), con `FLOAT_GAP` de separación. Puro.
pub fn float_header_title_max(inner_w: f32, right_w: f32) -> f32 {
    (inner_w - right_w - FLOAT_GAP).max(40.0)
}

/// Ancho mínimo del panel para que el título y la nota de la cabecera quepan
/// en una línea (con el padding del panel). Lo usa el llamador para ensanchar
/// el popup antes de reservar el Area.
pub fn float_labels_width(ctx: &egui::Context, app: &App, left: &str, right: &str) -> f32 {
    let width = |text: &str| {
        ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.to_string(), app.ui_font(-1.0), Color32::TRANSPARENT)
                .size().x
        })
    };
    width(left) + width(right) + FLOAT_GAP + 2.0 * FLOAT_PAD + 2.0 * FLOAT_INNER_PAD_X
}

/// Alto de la etiqueta pequeña de una columna («Vista previa»).
pub fn float_label_h(ctx: &egui::Context, app: &App) -> f32 {
    float_cell_h(ctx, app.ui_font(-2.0)) + 2.0
}

/// Ancho que ocupan juntas las etiquetas de la derecha de la cabecera
/// (contador y nota). Puro, para poder recortar el título antes de dibujar.
pub fn float_header_labels_w(
    p: &egui::Painter,
    font: &FontId,
    count: Option<&str>,
    note: Option<&str>,
) -> f32 {
    let w = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::TRANSPARENT).size().x;
    let count_w = count.filter(|t| !t.is_empty()).map_or(0.0, w);
    let note_w = note.filter(|t| !t.is_empty()).map_or(0.0, w);
    let gap = if count_w > 0.0 && note_w > 0.0 { FLOAT_GAP } else { 0.0 };
    count_w + note_w + gap
}

/// Fila de cabecera del panel: título a la izquierda y contador/nota a la
/// derecha, en la fuente de UI un punto más chica y en tono apagado.
/// Devuelve el ancho que ocuparon las etiquetas de la derecha.
pub fn float_header(
    ui: &egui::Ui,
    app: &App,
    rect: Rect,
    title: &str,
    count: Option<&str>,
    note: Option<&str>,
) -> f32 {
    let p = ui.painter();
    let th = &app.theme;
    let small = app.ui_font(-1.0);
    let muted = th.muted();
    let count = count.filter(|t| !t.is_empty());
    let note = note.filter(|t| !t.is_empty());
    let right_w = float_header_labels_w(p, &small, count, note);
    let title_max = float_header_title_max(rect.width() - 2.0 * FLOAT_INNER_PAD_X, right_w);
    let shown = truncate_right(p, title, small.clone(), muted, title_max);
    let cy = rect.center().y;
    let mut x = rect.right() - FLOAT_INNER_PAD_X;
    if let Some(c) = count {
        p.text(Pos2::new(x, cy), Align2::RIGHT_CENTER, c, small.clone(), muted);
        x -= p.layout_no_wrap(c.to_string(), small.clone(), muted).size().x;
    }
    if let Some(n) = note {
        if count.is_some() {
            x -= FLOAT_GAP;
        }
        p.text(Pos2::new(x, cy), Align2::RIGHT_CENTER, n, small.clone(), muted);
    }
    p.text(
        Pos2::new(rect.left() + FLOAT_INNER_PAD_X, cy),
        Align2::LEFT_CENTER,
        shown,
        small,
        muted,
    );
    right_w
}

/// Fila del pie del panel: regla superior de 1 px, `left` a la izquierda
/// (p. ej. «↓ 8 más») y a la derecha la primera ayuda de `help` que quepa sin
/// pisar a `left`. Todo en tono apagado.
pub fn float_footer(ui: &egui::Ui, app: &App, rect: Rect, left: &str, help: &[&str]) {
    let p = ui.painter();
    let th = &app.theme;
    let font = app.ui_font(-1.0);
    let width = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), th.muted()).size().x;
    let avail = rect.width() - 2.0 * FLOAT_INNER_PAD_X;
    let left_w = if left.is_empty() { 0.0 } else { width(left) + 2.0 * FLOAT_GAP };
    let right = help.iter().copied().find(|h| width(h) + left_w <= avail);
    if left.is_empty() && right.is_none() {
        return;
    }
    hsep(p, rect.left(), rect.right(), rect.top() + 0.5, th);
    if !left.is_empty() {
        p.text(
            Pos2::new(rect.left() + FLOAT_INNER_PAD_X, rect.center().y),
            Align2::LEFT_CENTER,
            left,
            font.clone(),
            th.muted(),
        );
    }
    if let Some(r) = right {
        p.text(
            Pos2::new(rect.right() - FLOAT_INNER_PAD_X, rect.center().y),
            Align2::RIGHT_CENTER,
            r,
            font,
            th.muted(),
        );
    }
}

/// `true` si el pie tendría algo que enseñar (para dimensionar el panel).
pub fn float_footer_has_text(
    p: &egui::Painter,
    font: &FontId,
    width: f32,
    left: &str,
    help: &[&str],
) -> bool {
    let w = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::TRANSPARENT).size().x;
    let avail = width - 2.0 * FLOAT_INNER_PAD_X;
    let left_w = if left.is_empty() { 0.0 } else { w(left) + 2.0 * FLOAT_GAP };
    !left.is_empty() || help.iter().any(|h| w(h) + left_w <= avail)
}

/// Ayuda corta de teclado que comparten todos los selectores, de la más
/// completa a la más corta.
pub const FLOAT_HELP: &[&str] = &["↑↓ mover · ↵/⇥ elegir · esc cerrar", "↑↓ · ↵ elegir · esc"];

/// Estado visual de una fila de lista, con los mismos colores que las
/// tarjetas de la barra lateral (`card_colors`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// Fila normal: sin fondo.
    Idle,
    /// Bajo el puntero.
    Hovered,
    /// Seleccionada.
    Selected,
}

/// Fondo de una fila según su estado.
pub fn float_row_fill(th: &Theme, state: RowState) -> Color32 {
    match state {
        RowState::Idle => Color32::TRANSPARENT,
        RowState::Hovered => theme::mix(th.surface(), th.foreground, 0.03),
        RowState::Selected => theme::mix(th.surface(), th.foreground, 0.05),
    }
}

/// Borde de una fila según su estado.
pub fn float_row_edge(th: &Theme, state: RowState) -> Color32 {
    match state {
        RowState::Idle | RowState::Hovered => th.border(),
        RowState::Selected => theme::mix(th.border(), th.foreground, 0.25),
    }
}

/// Fondo y borde de una fila de lista: como una tarjeta de la barra lateral,
/// con radio 6 y a todo el ancho de la lista.
pub fn float_row_bg(p: &egui::Painter, th: &Theme, rect: Rect, selected: bool, hovered: bool) {
    let state = if selected {
        RowState::Selected
    } else if hovered {
        RowState::Hovered
    } else {
        return;
    };
    p.rect_filled(rect, FLOAT_ROW_RADIUS, float_row_fill(th, state));
    p.rect_stroke(
        rect,
        FLOAT_ROW_RADIUS,
        Stroke::new(1.0, float_row_edge(th, state)),
        StrokeKind::Inside,
    );
}

/// Corta una cadena por la derecha, conservando el inicio y añadiendo "…".
/// Lo usan las filas de los selectores y los títulos de la cabecera.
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
    fn titulo_de_la_cabecera_deja_sitio_a_la_nota() {
        // Con sitio de sobra, el título ocupa todo menos la nota y el hueco.
        assert_eq!(float_header_title_max(400.0, 60.0), 400.0 - 60.0 - FLOAT_GAP);
        // Sin nota, el título usa el ancho entero.
        assert_eq!(float_header_title_max(400.0, 0.0), 400.0 - FLOAT_GAP);
        // Panel muy angosto: siempre queda un mínimo legible.
        assert_eq!(float_header_title_max(30.0, 0.0), 40.0);
        assert!(float_header_title_max(30.0, 30.0) >= 40.0);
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
            assert_ne!(th.cursorline(), th.hoverline(), "{name}: filas iguales");
        }
        assert_eq!(Sep::Pill, Sep::Pill);
        assert_ne!(Sep::Pill, Sep::None);
    }

    #[test]
    fn flotantes_usan_el_lenguaje_de_las_tarjetas() {
        for name in ["Dark", "Light", "Dracula"] {
            let th = theme::by_name(name);
            // Panel: la superficie de la barra lateral y el borde liso del tema.
            assert_eq!(nvim_float_bg(&th), th.surface(), "{name}: fondo del panel");
            assert_eq!(nvim_border(&th), th.border(), "{name}: borde del panel");
            assert_ne!(nvim_float_bg(&th), th.background, "{name}: fondo sin levantar");
            // Fila seleccionada: como la tarjeta activa de la barra lateral.
            assert_eq!(
                float_row_fill(&th, RowState::Selected),
                theme::mix(th.surface(), th.foreground, 0.05),
                "{name}: fondo de fila seleccionada"
            );
            assert_eq!(
                float_row_edge(&th, RowState::Selected),
                theme::mix(th.border(), th.foreground, 0.25),
                "{name}: borde de fila seleccionada"
            );
            // Hover: como la tarjeta en hover; sin estado, sin fondo.
            assert_eq!(
                float_row_fill(&th, RowState::Hovered),
                theme::mix(th.surface(), th.foreground, 0.03),
                "{name}: fondo de fila en hover"
            );
            assert_eq!(float_row_edge(&th, RowState::Hovered), th.border());
            assert_eq!(float_row_fill(&th, RowState::Idle), Color32::TRANSPARENT);
            assert_eq!(float_row_edge(&th, RowState::Idle), th.border());
        }
        // Una fila ocupa todo el ancho de la lista (sin caret ni inset).
        assert_eq!(FLOAT_INNER_PAD_X, 10.0);
        assert_eq!(FLOAT_ICON_CX, FLOAT_INNER_PAD_X + FLOAT_ICON_W / 2.0);
        assert_eq!(FLOAT_TEXT_X, FLOAT_INNER_PAD_X + FLOAT_ICON_W + FLOAT_ICON_GAP);
        assert_eq!(FLOAT_ROW_RADIUS, 6.0);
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
