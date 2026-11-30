//! Barra superior plana tipo winbar: semáforos, controles de vista,
//! buscador con borde fino y avatar `[GP]`. Sin tarjetas ni sombras.

use egui::{Align2, Color32, FontId, Id, Rect, Sense, Stroke, pos2, vec2};

use crate::app::{App, Overlay, SettingsPage};
use crate::icons;
use crate::theme::Theme;
use crate::widgets;

const HEIGHT: f32 = 30.0;
const ICON: f32 = 22.0;

/// Holgura fija a la izquierda: en macOS deja sitio a los semáforos;
/// en Windows/Linux no los hay y basta el margen normal.
#[cfg(target_os = "macos")]
const LEFT_GUTTER: f32 = 78.0;
#[cfg(not(target_os = "macos"))]
const LEFT_GUTTER: f32 = 12.0;

/// Icono plano: muted en reposo, foreground en hover; sin fondo redondeado.
fn icon_button(
    ui: &mut egui::Ui,
    th: &Theme,
    id: Id,
    rect: Rect,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, th.surface2());
    }
    let color = if resp.hovered() {
        th.foreground
    } else {
        th.muted()
    };
    let icon = Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
    draw(ui.painter(), icon, color);
    resp.clicked()
}

/// Dos paneles superpuestos: mostrar/ocultar la barra lateral.
fn draw_tabs_icon(p: &egui::Painter, r: Rect, color: Color32) {
    let c = r.center();
    let back = Rect::from_min_size(pos2(c.x - 7.0, c.y - 6.0), vec2(11.0, 10.0));
    let front = Rect::from_min_size(pos2(c.x - 2.0, c.y - 2.0), vec2(11.0, 10.0));
    p.rect_stroke(
        back,
        0.0,
        Stroke::new(1.5, color),
        egui::StrokeKind::Outside,
    );
    p.rect_filled(front, 0.0, color.gamma_multiply(0.20));
    p.rect_stroke(
        front,
        0.0,
        Stroke::new(1.5, color),
        egui::StrokeKind::Outside,
    );
}

fn initials(name: &str) -> String {
    let out: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|w| w.chars().next())
        .flat_map(|c| c.to_uppercase().collect::<Vec<_>>())
        .collect();
    if out.is_empty() { "U".to_string() } else { out }
}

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

    // Holgura para los semáforos en macOS (en los demás sistemas, margen normal).
    let left = LEFT_GUTTER;
    let cy = bar.center().y;
    let rect_icon = |x: f32| Rect::from_center_size(pos2(x, cy), vec2(ICON, ICON));

    let sidebar_btn = rect_icon(bar.left() + left + ICON / 2.0);
    let settings_btn = rect_icon(bar.left() + left + ICON + 6.0 + ICON / 2.0);
    let toggle = icon_button(
        ui,
        &th,
        Id::new("title_toggle_sidebar"),
        sidebar_btn,
        &widgets::shortcut_label("Mostrar/ocultar pestañas (⌘⇧B)"),
        draw_tabs_icon,
    );
    let settings = icon_button(
        ui,
        &th,
        Id::new("title_settings"),
        settings_btn,
        &widgets::shortcut_label("Configuración (⌘,)"),
        icons::gear,
    );

    // Buscador tipo cmdline: rect de borde 1 px, sin relleno ni sombra.
    let search_w = (560.0_f32).min(bar.width() * 0.46).max(180.0);
    let search = Rect::from_center_size(pos2(bar.center().x, cy), vec2(search_w, 22.0));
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
    let search_icon = Rect::from_center_size(pos2(search.left() + 18.0, cy), vec2(14.0, 14.0));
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
        .on_hover_text("Buscar sesiones, agentes, archivos…");

    // Lado derecho: nueva pestaña y avatar en texto, estilo Neovim.
    let plus = rect_icon(bar.right() - 52.0);
    let new_tab = icon_button(
        ui,
        &th,
        Id::new("title_new_tab"),
        plus,
        &widgets::shortcut_label("Nueva pestaña (⌘T)"),
        icons::plus,
    );

    let avatar = Rect::from_center_size(pos2(bar.right() - 22.0, cy), vec2(36.0, HEIGHT));
    let avatar_resp = ui
        .interact(avatar, Id::new("title_avatar"), Sense::click())
        .on_hover_text(&app.user_name);
    let label = format!("[{}]", initials(&app.user_name));
    p.text(
        avatar.center(),
        Align2::CENTER_CENTER,
        label,
        app.ui_bold(0.0),
        if avatar_resp.hovered() {
            th.foreground
        } else {
            th.accent
        },
    );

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
    if new_tab {
        app.new_tab(&ctx, None);
    }
    if avatar_resp.clicked() {
        app.open_settings(SettingsPage::Account);
    }
}
