//! Barra superior plana tipo winbar: semáforos, controles de vista,
//! buscador con borde fino y avatar `[GP]`. Sin tarjetas ni sombras.

use crate::widgets::TipExt;
use egui::{Align2, Color32, FontId, Id, Rect, Sense, Stroke, pos2, vec2};

use crate::app::{App, Overlay, SettingsPage};
use crate::icons;
use crate::model::SidebarSide;
use crate::widgets;

/// Altura de la barra. En macOS los semáforos nativos se reposicionan para
/// quedar centrados en ella (ver `macos_titlebar`).
pub const HEIGHT: f32 = 38.0;

/// Holgura fija a la izquierda: en macOS deja sitio a los semáforos;
/// en Windows/Linux no los hay y basta el margen normal.
#[cfg(target_os = "macos")]
const LEFT_GUTTER: f32 = 78.0;
#[cfg(not(target_os = "macos"))]
const LEFT_GUTTER: f32 = 12.0;

/// Corta el texto por la derecha para que quepa en el buscador.
fn fit_text(p: &egui::Painter, text: &str, font: FontId, color: Color32, max: f32) -> String {
    if p.layout_no_wrap(text.to_string(), font.clone(), color)
        .size()
        .x
        <= max
    {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let s: String = chars[..keep]
            .iter()
            .copied()
            .chain(std::iter::once('…'))
            .collect();
        if p.layout_no_wrap(s.clone(), font.clone(), color).size().x <= max {
            return s;
        }
    }
    "…".to_string()
}

/// Barra superior. Llamar desde `App::ui` dentro de un `Panel::top`.
pub fn title_bar(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let th = app.theme.clone();
    let (bar, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click_and_drag());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, th.surface());
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, th.border()),
    );
    if resp.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        doble_clic_en_barra(&ctx);
    }

    // Holgura para los semáforos en macOS (en los demás sistemas, margen normal).
    let left = LEFT_GUTTER;
    let cy = bar.center().y;
    let rect_icon = |x: f32| icons::button_rect(pos2(x, cy));

    let sidebar_btn = rect_icon(bar.left() + left + icons::BTN / 2.0);
    let settings_btn = rect_icon(bar.left() + left + icons::BTN * 1.5 + icons::BTN_GAP);
    let toggle = icons::button(
        ui,
        &th,
        Id::new("title_toggle_sidebar"),
        sidebar_btn,
        &widgets::shortcut_label("Mostrar/ocultar pestañas (⌘⇧B)"),
        match app.settings.sidebar_side {
            SidebarSide::Left => icons::tabs,
            SidebarSide::Right => icons::tabs_right,
        },
    );
    let settings = icons::button(
        ui,
        &th,
        Id::new("title_settings"),
        settings_btn,
        &widgets::shortcut_label("Configuración (⌘,)"),
        icons::gear,
    );

    // Buscador tipo cmdline: rect de borde 1 px, sin relleno ni sombra.
    let search_w = (560.0_f32).min(bar.width() * 0.46).max(180.0);
    let search = Rect::from_center_size(pos2(bar.center().x, cy), vec2(search_w, 26.0));
    p.rect_stroke(
        search,
        4.0,
        Stroke::new(1.0, widgets::nvim_border(&th)),
        egui::StrokeKind::Inside,
    );
    let font = app.ui_font(0.0);
    let hint = "Buscar sesiones, agentes, archivos…";
    let shortcut_x = search.right() - 12.0;
    // Lupa dibujada (mismo trazo de 1.5 px que el resto de iconos), en vez
    // del glifo ⌕ que cae en la fuente de respaldo y sale diminuto.
    let search_icon = Rect::from_center_size(pos2(search.left() + 18.0, cy), vec2(icons::GLYPH, icons::GLYPH));
    icons::search(&p, search_icon, th.muted());
    let hint_x = search.left() + 30.0;
    let hint_w = (shortcut_x - 10.0 - hint_x).max(20.0);
    p.text(
        pos2(hint_x, cy),
        Align2::LEFT_CENTER,
        fit_text(&p, &hint, font.clone(), th.muted(), hint_w),
        font.clone(),
        th.muted(),
    );
    p.text(
        pos2(shortcut_x, cy),
        Align2::RIGHT_CENTER,
        &widgets::shortcut_label("⌘P"),
        font.clone(),
        th.muted(),
    );
    let search_resp = ui
        .interact(search, Id::new("title_search"), Sense::click())
        .tip("Buscar sesiones, agentes, archivos…");

    // Lado derecho: campanita e iniciales entre llaves (como una variable), en
    // el color de acento del tema. Hueco BTN_GAP entre ambos.
    let initials = crate::model::display_initials(&app.user_name, app.settings.initials.as_deref());
    let label_font = app.ui_bold(0.0);
    let brace_w = |t: &str| p.layout_no_wrap(t.to_owned(), label_font.clone(), th.accent).size().x;
    let label_w = brace_w(&format!("{{{initials}}}"));
    let avatar_w = label_w + 2.0 * icons::BTN_GAP;
    let avatar = Rect::from_center_size(pos2(bar.right() - 12.0 - avatar_w / 2.0, cy), vec2(avatar_w, icons::BTN));
    // Campanita de novedades, con punto si hay versión nueva.
    let bell = rect_icon(avatar.left() - icons::BTN_GAP - icons::BTN / 2.0);
    let bell_clicked = icons::button(
        ui,
        &th,
        Id::new("title_bell"),
        bell,
        "Novedades y actualizaciones",
        icons::bell,
    );
    if let Some(key) = app.updates.notice_key() {
        // Rebota hasta que el aviso se ve (campanita o flotante).
        let settled = app.frames >= crate::updates::FOCUS_GRACE_FRAMES;
        let hop = if !settled || app.bell_open || app.updates.notice_seen.as_ref() == Some(&key) {
            0.0
        } else {
            let t = ui.input(|i| i.time);
            let (hop, next) = crate::updates::bell_bounce(t);
            ui.ctx().request_repaint_after(next);
            hop
        };
        let dot = bell.center() + vec2(5.5, -5.5 - hop);
        p.circle_filled(dot, 5.0, th.surface());
        p.circle_filled(dot, 3.5, th.accent);
    }
    app.bell_anchor = Some(bell);
    if bell_clicked {
        app.bell_open = !app.bell_open;
    }
    let avatar_resp = ui
        .interact(avatar, Id::new("title_avatar"), Sense::click())
        .tip(&app.user_name);
    // Llaves un poco más tenues que las letras; todo en th.accent.
    let hovered = avatar_resp.hovered();
    let letters = if hovered { th.foreground } else { th.accent };
    let braces = if hovered { th.foreground } else { th.accent.gamma_multiply(0.65) };
    let lay = |t: &str, c| p.layout_no_wrap(t.to_owned(), label_font.clone(), c);
    let (lb, mid, rb) = (lay("{", braces), lay(&initials, letters), lay("}", braces));
    let mut x = avatar.center().x - label_w / 2.0;
    for g in [lb, mid, rb] {
        let w = g.size().x;
        p.galley(pos2(x, cy - g.size().y / 2.0), g, letters);
        x += w;
    }

    // Aplicar acciones al final, cuando ya no hay préstamos pendientes.
    if toggle {
        app.toggle_sidebar();
    }
    if settings {
        app.overlay = Overlay::Settings {
            page: SettingsPage::Appearance,
        };
    }
    if search_resp.clicked() {
        app.overlay = Overlay::Palette {
            query: String::new(),
            selected: 0,
        };
    }
    if avatar_resp.clicked() {
        app.open_settings(SettingsPage::Account);
    }
}

/// Doble clic en una zona libre de la barra: en macOS respeta la preferencia
/// del sistema; en los demás, maximiza o restaura como una barra nativa.
fn doble_clic_en_barra(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    {
        let _ = ctx;
        crate::macos_titlebar::doble_clic_en_barra();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let maximizada = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximizada));
    }
}
