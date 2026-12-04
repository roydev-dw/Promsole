//! Barra lateral de pestañas vertical: buscador, lista de
//! sesiones con ruta/rama, menú contextual y las mismas acciones de siempre.

use crate::widgets::TipExt;
use std::path::Path;

use egui::{Align2, Color32, FontId, Id, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, App, Overlay, short_path};
use crate::icons;
use crate::model::{TAB_COLORS, Tab};
use crate::theme::{self, Theme};
use crate::widgets;
use crate::workspaces::{self, Item};

const ROW_H: f32 = 66.0;
const BTN: f32 = icons::BTN;
/// Holgura vertical dentro de la tarjeta (arriba y abajo).
const CARD_PAD_Y: f32 = 8.0;
/// Interlineado entre las tres líneas de texto de la tarjeta.
const LINE_GAP: f32 = 4.0;
/// Las cajas de línea llevan más aire abajo (descendentes) que tinta arriba:
/// se baja el bloque para que la tinta quede simétrica en la tarjeta.
const INK_SHIFT: f32 = 2.0;

/// Centros verticales de las líneas que realmente se dibujan (2 o 3), con
/// interlineado uniforme y el bloque centrado dentro de la tarjeta.
fn line_centers(p: &egui::Painter, rect: Rect, fonts: &[FontId]) -> Vec<f32> {
    let heights: Vec<f32> = fonts
        .iter()
        .map(|f| p.layout_no_wrap("Hg".into(), f.clone(), Color32::WHITE).size().y)
        .collect();
    let total = heights.iter().sum::<f32>() + LINE_GAP * heights.len().saturating_sub(1) as f32;
    let available = (rect.height() - 2.0 * CARD_PAD_Y).max(0.0);
    let mut y = if total <= available {
        rect.top() + CARD_PAD_Y + (available - total) * 0.5
    } else {
        rect.top() + (rect.height() - total) * 0.5
    };
    y += INK_SHIFT;
    let mut centers = Vec::with_capacity(heights.len());
    for h in heights {
        centers.push(y + h * 0.5);
        y += h + LINE_GAP;
    }
    centers
}

/// Índice de inserción (0..=n) donde caería la pestaña que se arrastra,
/// comparando la posición del puntero con el centro de cada fila visible.
fn drop_index(rects: &[(usize, Rect)], pointer: Option<egui::Pos2>) -> usize {
    let Some(p) = pointer else { return rects.last().map(|(i, _)| *i + 1).unwrap_or(0) };
    for &(i, r) in rects {
        if p.y < r.center().y {
            return i;
        }
    }
    rects.last().map(|(i, _)| *i + 1).unwrap_or(0)
}

/// Mueve la pestaña `from` a la posición de inserción `to` (en el vector
/// original) y devuelve el índice activo, que sigue señalando la MISMA pestaña.
fn move_tab_index(len: usize, active: usize, from: usize, to: usize) -> usize {
    if from >= len {
        return active.min(len.saturating_sub(1));
    }
    let mut order: Vec<usize> = (0..len).collect();
    let moved = order.remove(from);
    order.insert(to.min(order.len()), moved);
    order.iter().position(|&i| i == active).unwrap_or_else(|| active.min(order.len().saturating_sub(1)))
}

/// Aplica el reordenamiento y limpia el estado de arrastre.
fn move_tab(app: &mut App, from: usize, to: usize) {
    let len = app.tabs.len();
    if from >= len || to > len || from == to || from + 1 == to {
        app.tab_drag = None;
        return;
    }
    let new_active = move_tab_index(len, app.active, from, to);
    let tab = app.tabs.remove(from);
    app.tabs.insert(to.min(app.tabs.len()), tab);
    app.active = new_active;
    app.tab_drag = None;
    app.mark_dirty();
}

struct Row {
    /// Identidad de la tarjeta: primera pestaña del item (para el arrastre).
    id: u64,
    /// Ids de todas las pestañas del item.
    tab_ids: Vec<u64>,
    /// Pestaña que representa al item (activa, si es workspace).
    active_id: u64,
    workspace: Option<usize>,
    title: String,
    path: String,
    branch: String,
    color: Option<usize>,
    running: bool,
    finish_mark: Option<crate::notify::FinishMark>,
    insertions: usize,
    deletions: usize,
}

/// Convierte los items puros en filas con la información que pinta la tarjeta.
fn build_rows(app: &App, items: Vec<Item>, filter: &str) -> Vec<(usize, Row)> {
    items
        .into_iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let active_id = if let Some(wi) = item.workspace {
                workspaces::active_tab_id(&app.workspaces, wi).unwrap_or(item.tab_ids[0])
            } else {
                item.tab_ids[0]
            };
            let tab = app.tabs.iter().find(|t| t.id == active_id)?;
            let cwd = app.panes.get(&tab.focused).map(|p| p.cwd_string()).unwrap_or_default();
            let path = short_path(&cwd);
            let mut title = if let Some(wi) = item.workspace {
                app.workspaces[wi].name.clone()
            } else {
                row_title(app, tab, &path, &cwd)
            };
            let (branch, running, insertions, deletions) = app
                .panes
                .get(&tab.focused)
                .map(|p| {
                    let gs = p.git_status.unwrap_or_default();
                    (p.git_branch.clone(), p.is_running(), gs.insertions, gs.deletions)
                })
                .unwrap_or_default();
            if !filter.is_empty()
                && !title.to_lowercase().contains(filter)
                && !path.to_lowercase().contains(filter)
                && !branch.to_lowercase().contains(filter)
                && !item.tab_ids.iter().any(|id| {
                    app.tabs
                        .iter()
                        .find(|t| t.id == *id)
                        .map(|t| app.tab_title(t).to_lowercase().contains(filter))
                        .unwrap_or(false)
                })
            {
                return None;
            }
            let color = item.workspace.and_then(|wi| app.workspaces[wi].color).or(tab.color);
            if item.workspace.is_some() && title.is_empty() {
                title = "Workspace".to_string();
            }
            let finish_mark = crate::notify::combined_mark(item.tab_ids.iter().map(|id| app.finish_marks.get(id).copied()));
            Some((
                i,
                Row {
                    id: item.tab_ids[0],
                    tab_ids: item.tab_ids,
                    active_id,
                    workspace: item.workspace,
                    title,
                    path,
                    branch,
                    color,
                    running,
                    finish_mark,
                    insertions,
                    deletions,
                },
            ))
        })
        .collect()
}

/// Muestra las muestras de color del menú contextual; devuelve la elegida.
fn color_menu(ui: &mut egui::Ui, app: &App, th: &Theme, current: Option<usize>) -> Option<Option<usize>> {
    let mut chosen = None;
    ui.label("Color");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        let names = ["Rojo", "Verde", "Amarillo", "Azul", "Magenta", "Cian", "Sin color"];
        let choices: Vec<Option<usize>> = (1..=TAB_COLORS).map(Some).chain(std::iter::once(None)).collect();
        for (choice, name) in choices.into_iter().zip(names) {
            let (swatch, resp) = ui.allocate_exact_size(vec2(icons::ICON_SIZE, icons::ICON_SIZE), Sense::click());
            let center = swatch.center();
            match choice {
                Some(c) => {
                    ui.painter().circle_filled(center, 8.0, th.ansi[c]);
                    ui.painter().circle_stroke(center, 8.0, Stroke::new(1.0, th.border()));
                }
                None => {
                    ui.painter().circle_stroke(center, 8.0, Stroke::new(1.0, th.muted()));
                    ui.painter().line_segment(
                        [pos2(center.x - 5.0, center.y + 5.0), pos2(center.x + 5.0, center.y - 5.0)],
                        Stroke::new(1.0, th.muted()),
                    );
                }
            }
            if current == choice {
                ui.painter().text(center + vec2(0.5, 0.5), Align2::CENTER_CENTER, "✓", app.ui_font(0.0), Color32::from_gray(30));
                ui.painter().text(center, Align2::CENTER_CENTER, "✓", app.ui_font(0.0), Color32::WHITE);
            }
            if resp.tip(name).clicked() {
                chosen = Some(choice);
            }
        }
    });
    chosen
}

/// Fila de un menú flotante: icono a la izquierda, texto y atajo a la derecha.
fn menu_row(
    ui: &mut egui::Ui,
    th: &Theme,
    label: &str,
    shortcut: Option<&str>,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    menu_row_ex(ui, th, label, shortcut, icon, true, false).clicked()
}

/// Fila de menú con opciones: `enabled = false` la pinta en gris y no
/// responde; `arrow` agrega la flecha › de submenú a la derecha.
fn menu_row_ex(
    ui: &mut egui::Ui,
    th: &Theme,
    label: &str,
    shortcut: Option<&str>,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
    enabled: bool,
    arrow: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(270.0), 28.0), sense);
    let open = arrow && egui::Popup::is_id_open(ui.ctx(), egui::containers::menu::SubMenu::id_from_widget_id(resp.id));
    if enabled && (resp.hovered() || open) {
        ui.painter().rect_filled(rect, 5.0, th.surface2());
    }
    let color = if enabled { th.foreground } else { th.muted().gamma_multiply(0.6) };
    let font = FontId::proportional(13.0);
    icon(ui.painter(), Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(icons::ICON_SIZE, icons::ICON_SIZE)), color);
    ui.painter().text(pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, label, font.clone(), color);
    if let Some(sc) = shortcut {
        let c = if enabled { th.muted() } else { th.muted().gamma_multiply(0.6) };
        ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, sc, font, c);
    }
    if arrow {
        let c = th.muted();
        let m = pos2(rect.right() - 14.0, rect.center().y);
        let st = Stroke::new(1.5, c);
        ui.painter().line_segment([m + vec2(-2.0, -4.0), m + vec2(2.0, 0.0)], st);
        ui.painter().line_segment([m + vec2(2.0, 0.0), m + vec2(-2.0, 4.0)], st);
    }
    resp
}

/// Submenú «Pestañas cerradas»: devuelve `Some(Some(i))` al elegir una
/// entrada, `Some(None)` al pedir «Borrar historial».
fn closed_submenu(ui: &mut egui::Ui, th: &Theme, list: &[crate::closed_tabs::ClosedTab]) -> Option<Option<usize>> {
    let mut out = None;
    ui.set_min_width(300.0);
    ui.set_max_width(300.0);
    if list.is_empty() {
        let (rect, _) = ui.allocate_exact_size(vec2(300.0, 32.0), Sense::hover());
        ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "No hay pestañas cerradas", FontId::proportional(13.0), th.muted());
        return None;
    }
    let now = chrono::Utc::now().timestamp();
    for (i, e) in list.iter().take(crate::closed_tabs::MENU_ENTRIES).enumerate() {
        let (rect, resp) = ui.allocate_exact_size(vec2(300.0, 44.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 5.0, th.surface2());
        }
        icons::terminal(ui.painter(), Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(icons::ICON_SIZE, icons::ICON_SIZE)), th.foreground);
        let tx = rect.left() + 32.0;
        let maxw = rect.right() - 10.0 - tx;
        let title = widgets::truncate_right(ui.painter(), &e.title, FontId::proportional(13.0), th.foreground, maxw);
        ui.painter().text(pos2(tx, rect.center().y - 8.0), Align2::LEFT_CENTER, title, FontId::proportional(13.0), th.foreground);
        let sub = format!("{} · {}", short_path(&e.cwd), crate::closed_tabs::ago_text(now, e.closed_at));
        let sub = widgets::truncate_left(ui.painter(), &sub, FontId::proportional(11.5), th.muted(), maxw);
        ui.painter().text(pos2(tx, rect.center().y + 9.0), Align2::LEFT_CENTER, sub, FontId::proportional(11.5), th.muted());
        if resp.clicked() {
            out = Some(Some(i));
            ui.close();
        }
    }
    ui.add_space(2.0);
    let (line, _) = ui.allocate_exact_size(vec2(300.0, 1.0), Sense::hover());
    ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, th.border()));
    if menu_row(ui, th, "Borrar historial", None, icons::close) {
        out = Some(None);
        ui.close();
    }
    out
}

/// Título de la fila: personalizado > programa en pantalla/ejecución > carpeta actual.
pub(crate) fn row_title(app: &App, tab: &Tab, path: &str, cwd: &str) -> String {
    if let Some(t) = &tab.custom_title {
        return t.clone();
    }
    let live = app
        .panes
        .get(&tab.focused)
        .map(|p| p.is_running() || p.in_alt_screen())
        .unwrap_or(false);
    let app_title = app.tab_title(tab);
    if live && app_title != path {
        return app_title;
    }
    let dir = Path::new(cwd);
    if dirs::home_dir().as_deref() == Some(dir) {
        return "Nueva sesión".to_string();
    }
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(app_title)
}

/// Corta una ruta por la IZQUIERDA con "…" para conservar el final del path.
fn truncate_left(p: &egui::Painter, text: &str, font: FontId, color: Color32, max: f32) -> String {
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

/// Corta una ruta por la DERECHA con "…" (útil antes de los números git).
pub(crate) fn truncate_right(p: &egui::Painter, text: &str, font: FontId, color: Color32, max: f32) -> String {
    if p.layout_no_wrap(text.to_string(), font.clone(), color).size().x <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let s: String = chars[..keep].iter().copied().chain(std::iter::once('…')).collect();
        if p.layout_no_wrap(s.clone(), font.clone(), color).size().x <= max {
            return s;
        }
    }
    "…".to_string()
}

/// Fondo y borde de una tarjeta, según color, estado activo y hover.
/// Versión pastel del color de pestaña `c` (mitad hacia el blanco).
const FINISH_DOT_GAP: f32 = 12.0;

pub(crate) fn finish_mark_color(th: &Theme, mark: crate::notify::FinishMark) -> Color32 {
    match mark {
        crate::notify::FinishMark::Succeeded => th.success(),
        crate::notify::FinishMark::Failed => th.error(),
    }
}

fn tab_pastel(th: &Theme, c: usize) -> Color32 {
    theme::mix(th.ansi[c], Color32::WHITE, 0.45)
}

fn card_colors(th: &Theme, color: Option<usize>, active: bool, hovered: bool) -> (Color32, Color32, f32) {
    match color {
        Some(c) => {
            // Pastel: el color de la pestaña aclarado hacia el blanco y aplicado
            // muy diluido sobre la superficie, para un tinte apenas perceptible.
            let pastel = tab_pastel(th, c);
            let t = if active { 0.12 } else if hovered { 0.10 } else { 0.08 };
            (
                theme::mix(th.surface(), pastel, t),
                theme::mix(th.surface(), pastel, if active { 0.42 } else { 0.32 }),
                1.0,
            )
        }
        None => {
            let t = if active { 0.10 } else if hovered { 0.08 } else { 0.04 };
            (
                theme::mix(th.surface(), th.foreground, t),
                if active { theme::mix(th.border(), th.foreground, 0.35) } else { th.border() },
                1.0,
            )
        }
    }
}

/// Ancho de los contadores `+N` / `-M` git de una tarjeta.
fn git_changes_width(p: &egui::Painter, font: FontId, ins: usize, del: usize) -> f32 {
    let mut w = 0.0;
    if ins > 0 {
        w += p.layout_no_wrap(format!("+{}", ins), font.clone(), Color32::WHITE).size().x;
    }
    if del > 0 {
        w += p.layout_no_wrap(format!("−{}", del), font, Color32::WHITE).size().x;
    }
    if ins > 0 && del > 0 {
        w += 6.0;
    }
    w
}

/// Dibuja los contadores git alineados a la derecha (verde / rojo).
fn paint_git_changes(
    p: &egui::Painter,
    font: FontId,
    th: &Theme,
    ins: usize,
    del: usize,
    right: f32,
    y: f32,
) {
    let mut x = right;
    if del > 0 {
        let text = format!("−{}", del);
        let w = p.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE).size().x;
        x -= w;
        p.text(pos2(x, y), Align2::LEFT_CENTER, text, font.clone(), th.ansi[1]);
        x -= 6.0;
    }
    if ins > 0 {
        let text = format!("+{}", ins);
        x -= p.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE).size().x;
        p.text(pos2(x, y), Align2::LEFT_CENTER, text, font, th.ansi[2]);
    }
}

/// Panel izquierdo. Llamar desde `App::ui` cuando `sidebar_visible` es true.
pub fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let th = app.theme.clone();
    let drag_from = app.tab_drag;
    let filter = app.tab_filter.trim().to_lowercase();

    let ids: Vec<u64> = app.tabs.iter().map(|t| t.id).collect();
    let items = workspaces::sidebar_items(&ids, &app.workspaces);
    let rows = build_rows(app, items, &filter);
    let active_id = app.tabs.get(app.active).map(|t| t.id);
    let pointer = ui.input(|i| i.pointer.hover_pos());

    egui::Panel::left("sidebar")
        .default_size(260.0)
        .min_size(180.0)
        .max_size(420.0)
        .resizable(true)
        .frame(
            egui::Frame::NONE
                .fill(th.surface())
                .inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 6 }),
        )
        .show(ui, |ui| {
            // ------------------------------------------------------ encabezado
            let mut tab_filter = app.tab_filter.clone();
            // Misma altura y mismo centro que la fila de pestañas del área
            // principal: la regla del filtro cae en su línea base.
            let (hdr, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), crate::tabstrip::HEIGHT),
                Sense::hover(),
            );
            {
                let gap = icons::BTN_GAP;
                // Botones centrados con el texto del buscador (misma línea central).
                let cy = hdr.bottom() - widgets::SEARCH_H * 0.5;
                // El trazo del + termina en el borde interior de las tarjetas.
                let plus = icons::button_rect(pos2(hdr.right() - 5.5, cy));
                let split = icons::button_rect(pos2(plus.left() - gap - BTN / 2.0, cy));
                let field = Rect::from_min_max(
                    pos2(hdr.left() + 0.5, hdr.bottom() - widgets::SEARCH_H),
                    pos2((split.left() - gap).max(hdr.left() + 44.0), hdr.bottom()),
                );
                widgets::search_field_at(ui, app, Id::new("tab_filter"), &mut tab_filter, "Buscar pestañas…", field);
                if icons::button(ui, &th, Id::new("sidebar_split"), split, "Dividir panel a la derecha", icons::split) {
                    app.do_action(Action::SplitRight, &ctx);
                }
                let presp = ui.interact(plus, Id::new("sidebar_new_menu"), Sense::click());
                if presp.hovered() || egui::Popup::is_id_open(&ctx, egui::Popup::default_response_id(&presp)) {
                    ui.painter().rect_filled(plus, icons::BTN_RADIUS, th.surface2());
                }
                let pcolor = if presp.hovered() { th.foreground } else { th.muted() };
                icons::plus(ui.painter(), plus, pcolor);
                if app.debug_new_menu && app.frames >= 60 {
                    app.debug_new_menu = false;
                    egui::Popup::open_id(&ctx, egui::Popup::default_response_id(&presp));
                }
                let mut choice: Option<bool> = None; // Some(false) = pestaña, Some(true) = workspace
                let mut reopen: Option<usize> = None;
                let mut clear_closed = false;
                let closed = app.closed_tabs.clone();
                let open_sub = app.debug_closed_submenu && app.frames >= 70;
                egui::Popup::menu(&presp).width(270.0).show(|ui| {
                    ui.set_min_width(270.0);
                    if menu_row(ui, &th, "Nueva pestaña", Some(&widgets::shortcut_label("⌘T")), icons::plus) {
                        choice = Some(false);
                        ui.close();
                    }
                    if menu_row(ui, &th, "Nuevo workspace", Some(&widgets::shortcut_label("⇧⌘N")), icons::layers) {
                        choice = Some(true);
                        ui.close();
                    }
                    ui.add_space(3.0);
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width().max(270.0), 1.0), Sense::hover());
                    ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, th.border()));
                    ui.add_space(3.0);
                    let has = !closed.is_empty();
                    let r = menu_row_ex(ui, &th, "Reabrir pestaña cerrada", Some(&widgets::shortcut_label("⇧⌘T")), icons::terminal, has, false);
                    if has && r.clicked() {
                        reopen = Some(0);
                        ui.close();
                    }
                    let sub = menu_row_ex(ui, &th, "Pestañas cerradas", None, icons::clock, true, true);
                    if open_sub {
                        // Depuración: egui sólo abre el submenú con el mouse encima;
                        // lo marcamos como «visible» para que no se reinicie.
                        let sid = egui::containers::menu::SubMenu::id_from_widget_id(sub.id);
                        egui::containers::menu::MenuState::mark_shown(ui.ctx(), sid);
                        egui::containers::menu::MenuState::from_ui(ui, |st, _| st.open_item = Some(sid));
                    }
                    if let Some(r) = egui::containers::menu::SubMenu::new().show(ui, &sub, |ui| closed_submenu(ui, &th, &closed)) {
                        match r.inner {
                            Some(Some(i)) => reopen = Some(i),
                            Some(None) => clear_closed = true,
                            None => {}
                        }
                    }
                });
                match choice {
                    Some(false) => app.new_tab(&ctx, None),
                    Some(true) => app.new_workspace(&ctx),
                    None => {}
                }
                if let Some(i) = reopen {
                    app.reopen_closed(i, &ctx);
                }
                if clear_closed {
                    app.clear_closed_tabs();
                }
            }
            app.tab_filter = tab_filter;
            ui.add_space(6.0);

            // ---------------------------------------------------------- filas
            let mut clicked: Option<u64> = None;
            let mut close_tab: Option<u64> = None;
            let mut close_ws: Option<usize> = None;
            let mut ungroup_ws: Option<usize> = None;
            let mut rename_tab: Option<u64> = None;
            let mut rename_ws: Option<usize> = None;
            let mut set_tab_color: Option<(u64, Option<usize>)> = None;
            let mut set_ws_color: Option<(usize, Option<usize>)> = None;
            let mut menu_action: Option<(u64, Action)> = None;
            let mut settings_click = false;
            let mut settings_close = false;
            let mut pending_move: Option<(u64, usize)> = None;
            let mut pending_group: Option<(u64, u64)> = None;
            let mut center_target: Option<u64> = None;

            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let mut row_rects: Vec<(usize, Rect)> = Vec::new();
                let mut drag_released = false;
                for (i, row) in &rows {
                    if !row_rects.is_empty() {
                        ui.add_space(2.0); // separación entre tarjetas
                    }
                    let slot = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover()).0;
                    // La tarjeta ocupa todo el ancho del panel (8px de margen).
                    let rect = slot;
                    let id = Id::new(("sidebar_item", row.id));
                    let resp = ui.interact(rect, id, Sense::click_and_drag());
                    if resp.drag_started() {
                        app.tab_drag = Some(row.id);
                    }
                    if resp.drag_stopped() {
                        drag_released = true;
                    }
                    // Un workspace está activo si alguna de sus pestañas lo está.
                    let active = active_id.map(|a| row.tab_ids.contains(&a)).unwrap_or(false)
                        && !app.settings_selected;
                    // Zona central (50 %): soltar aquí agrupa con esta tarjeta.
                    let in_center = drag_from
                        .filter(|from| !row.tab_ids.contains(from))
                        .and_then(|from| pointer.map(|p| (from, p)))
                        .map(|(from, p)| {
                            p.x >= rect.left()
                                && p.x <= rect.right()
                                && p.y >= rect.top() + rect.height() * 0.25
                                && p.y <= rect.top() + rect.height() * 0.75
                                && from != row.active_id
                        })
                        .unwrap_or(false);
                    if in_center {
                        center_target = Some(row.active_id);
                    }
                    // El hover se mide con el puntero, no con resp: cuando el
                    // cursor está sobre la ×, egui le da el hover al botón
                    // interno y resp.hovered() parpadea entre cuadros.
                    let hovered = ui.rect_contains_pointer(rect);

                    // Cada pestaña es una tarjeta: fondo propio y borde siempre visible.
                    let (fill, edge, edge_w) = card_colors(&th, row.color, active, hovered);
                    ui.painter().rect_filled(rect, 8.0, fill);
                    ui.painter().rect_stroke(rect, 8.0, Stroke::new(edge_w, edge), StrokeKind::Inside);
                    if in_center {
                        ui.painter().rect_stroke(
                            rect.expand(1.0), 8.0, Stroke::new(2.0, th.accent), StrokeKind::Inside,
                        );
                    }
                    // Líneas reales de cada tarjeta, centradas verticalmente:
                    // workspace = título (con contador) + ruta/rama; pestaña =
                    // título + ruta + rama sólo si existe.
                    let title_font = app.ui_bold(0.0);
                    let path_font = FontId::monospace(11.5);
                    let branch_font = FontId::monospace(11.5);
                    let change_font = FontId::monospace(11.0);
                    let is_ws = row.workspace.is_some();
                    let has_branch = !row.branch.is_empty();
                    let detail_font = if has_branch { &branch_font } else { &path_font };
                    let centers = if is_ws {
                        line_centers(ui.painter(), rect, &[title_font.clone(), detail_font.clone()])
                    } else if has_branch {
                        line_centers(ui.painter(), rect, &[title_font.clone(), path_font.clone(), branch_font.clone()])
                    } else {
                        line_centers(ui.painter(), rect, &[title_font.clone(), path_font.clone()])
                    };
                    let title_y = centers[0];
                    let path_y = if is_ws { *centers.last().unwrap() } else { centers[1] };
                    let branch_y = if is_ws { path_y } else { *centers.get(2).unwrap_or(&path_y) };
                    let changes_y = if has_branch { branch_y } else { path_y };

                    // Columna izquierda: capas para workspaces, ">_" para pestañas.
                    let icon_color = th.muted();
                    let icon_x = rect.left() + 12.0;
                    if is_ws {
                        icons::layers(
                            ui.painter(),
                            Rect::from_center_size(pos2(icon_x + 7.0, title_y), vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
                            if active { th.accent } else { icon_color },
                        );
                    } else {
                        icons::terminal(
                            ui.painter(),
                            Rect::from_center_size(pos2(icon_x + 7.0, title_y), vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
                            if active { th.accent } else { icon_color },
                        );
                    }

                    let text_x = rect.left() + 34.0;
                    // Zona derecha: punto de ejecución y ×, con 6px de holgura.
                    let dot_x = rect.right() - 44.0;
                    let text_max = (dot_x - 6.0 - text_x).max(20.0);
                    let has_changes = row.insertions > 0 || row.deletions > 0;
                    let changes_w = if has_changes {
                        git_changes_width(ui.painter(), change_font.clone(), row.insertions, row.deletions)
                    } else {
                        0.0
                    };
                    let changes_right = rect.right() - 10.0;
                    // El contador del workspace va en la fila del título, en
                    // muted y alineado a la derecha, sin tapar la × (22 px).
                    let badge = if is_ws { Some(if row.tab_ids.len() == 1 { "1 pestaña".to_string() } else { format!("{} pestañas", row.tab_ids.len()) }) } else { None };
                    let badge_right = rect.right() - 32.0;
                    let badge_w = badge.as_ref().map(|b| {
                        ui.painter().layout_no_wrap(b.clone(), path_font.clone(), th.muted()).size().x + 8.0
                    }).unwrap_or(0.0);
                    let ws_mark_reserve = if is_ws && row.finish_mark.is_some() { FINISH_DOT_GAP } else { 0.0 };
                    let title_max = if is_ws {
                        (badge_right - badge_w - 8.0 - ws_mark_reserve - text_x).max(20.0)
                    } else {
                        text_max
                    };
                    // Negrita real (Inter SemiBold), sin dibujar el texto dos veces.
                    let title = truncate_right(ui.painter(), &row.title, title_font.clone(), th.foreground, title_max);
                    ui.painter().text(pos2(text_x, title_y), Align2::LEFT_CENTER, title, title_font, th.foreground);
                    if let Some(badge) = badge {
                        ui.painter().text(
                            pos2(badge_right, title_y), Align2::RIGHT_CENTER, badge,
                            path_font.clone(), th.muted(),
                        );
                    }

                    // Segunda línea: la ruta, o la rama de la pestaña activa
                    // del workspace cuando tenemos una rama que mostrar.
                    let path_reserve = if has_changes && !has_branch { changes_w + 10.0 } else { 0.0 };
                    let path_max = (text_max - path_reserve).max(20.0);
                    if !has_branch {
                        let path = truncate_left(ui.painter(), &row.path, path_font.clone(), th.muted(), path_max);
                        ui.painter().text(pos2(text_x, path_y), Align2::LEFT_CENTER, path, path_font.clone(), th.muted());
                    }

                    if has_branch {
                        let branch_color = theme::mix(th.muted(), th.foreground, 0.25);
                        icons::branch(
                            ui.painter(),
                            Rect::from_center_size(pos2(text_x + 7.0, branch_y), vec2(14.0, 14.0)),
                            branch_color,
                        );
                        let branch_x = text_x + 16.0;
                        let branch_max = if has_changes {
                            (changes_right - changes_w - 10.0 - branch_x).max(20.0)
                        } else {
                            (rect.right() - 10.0 - branch_x).max(20.0)
                        };
                        let branch = truncate_right(ui.painter(), &row.branch, branch_font.clone(), branch_color, branch_max);
                        ui.painter().text(
                            pos2(branch_x, branch_y),
                            Align2::LEFT_CENTER,
                            branch,
                            branch_font,
                            branch_color,
                        );
                    }
                    if has_changes {
                        paint_git_changes(
                            ui.painter(), change_font, &th, row.insertions, row.deletions,
                            changes_right, changes_y,
                        );
                    }

                    // Sin distintivo: la × (22×22) aparece sólo al hover de la tarjeta.
                    let close_rect = widgets::close_rect_at(rect, title_y);
                    // Registrar siempre el botón: si sólo se registrara en
                    // hover, el primer clic se pierde al cambiar el foco.
                    let cresp = ui.interact(close_rect, id.with("close"), Sense::click());
                    if row.running && !is_ws {
                        ui.painter().circle_filled(pos2(dot_x, title_y), 3.0, th.accent);
                    } else if let Some(mark) = row.finish_mark {
                        let mark_x = if is_ws { badge_right - badge_w - 3.0 } else { dot_x };
                        ui.painter().circle_filled(pos2(mark_x, title_y), 3.5, finish_mark_color(&th, mark));
                    }
                    if hovered {
                        widgets::paint_close(ui.painter(), close_rect, &th, cresp.hovered());
                    }

                    // La × también responde al clic: evita que ese mismo clic
                    // active la pestaña (ambos rectángulos se traslapan).
                    if cresp.clicked() || resp.middle_clicked() {
                        if let Some(wi) = row.workspace {
                            close_ws = Some(wi);
                        } else {
                            close_tab = Some(row.active_id);
                        }
                    } else if resp.clicked() {
                        clicked = Some(row.active_id);
                    }
                    if resp.double_clicked() {
                        if let Some(wi) = row.workspace {
                            rename_ws = Some(wi);
                        } else {
                            rename_tab = Some(row.active_id);
                        }
                    }
                    resp.context_menu(|ui| {
                        ui.set_min_width(190.0);
                        if let Some(wi) = row.workspace {
                            if ui.button("Renombrar workspace").clicked() {
                                rename_ws = Some(wi);
                                ui.close();
                            }
                            if let Some(c) = color_menu(ui, app, &th, row.color) {
                                set_ws_color = Some((wi, c));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Desagrupar").clicked() {
                                ungroup_ws = Some(wi);
                                ui.close();
                            }
                            if ui.button("Cerrar workspace").clicked() {
                                close_ws = Some(wi);
                                ui.close();
                            }
                        } else {
                            if ui.button("Renombrar pestaña").clicked() {
                                rename_tab = Some(row.active_id);
                                ui.close();
                            }
                            if let Some(c) = color_menu(ui, app, &th, row.color) {
                                set_tab_color = Some((row.active_id, c));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Dividir panel a la derecha").clicked() {
                                menu_action = Some((row.active_id, Action::SplitRight));
                                ui.close();
                            }
                            if ui.button("Dividir panel hacia abajo").clicked() {
                                menu_action = Some((row.active_id, Action::SplitDown));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Mover pestaña a la izquierda").clicked() {
                                menu_action = Some((row.active_id, Action::MoveTabLeft));
                                ui.close();
                            }
                            if ui.button("Mover pestaña a la derecha").clicked() {
                                menu_action = Some((row.active_id, Action::MoveTabRight));
                                ui.close();
                            }
                            if ui.button("Agrupar con la pestaña siguiente").clicked() {
                                menu_action = Some((row.active_id, Action::GroupWithNext));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Cerrar pestaña").clicked() {
                                close_tab = Some(row.active_id);
                                ui.close();
                            }
                            if ui.button("Cerrar otras pestañas").clicked() {
                                menu_action = Some((row.active_id, Action::CloseOtherTabs));
                                ui.close();
                            }
                        }
                    });
                    if drag_from == Some(row.id) {
                        // Fila arrastrada: se deja en su sitio, semitransparente.
                        let bg = th.background;
                        ui.painter().rect_filled(
                            rect,
                            8.0,
                            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 150),
                        );
                    }
                    row_rects.push((*i, rect));
                }

                // ------------------------------------- fila de Configuración
                if app.settings_view.is_some() {
                    if !rows.is_empty() {
                        ui.add_space(2.0);
                    }
                    let slot = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover()).0;
                    let rect = slot;
                    let id = Id::new("sidebar_settings");
                    let resp = ui.interact(rect, id, Sense::click());
                    let active = app.settings_selected;
                    let hovered = ui.rect_contains_pointer(rect);
                    // Configuración usa la misma tarjeta que las pestañas.
                    let (fill, edge, edge_w) = card_colors(&th, None, active, hovered);
                    ui.painter().rect_filled(rect, 8.0, fill);
                    ui.painter().rect_stroke(rect, 8.0, Stroke::new(edge_w, edge), StrokeKind::Inside);
                    let icon_color = if active { th.foreground } else { th.muted() };
                    icons::gear(
                        ui.painter(),
                        Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
                        icon_color,
                    );
                    let title_color = if active || hovered { th.foreground } else { th.muted() };
                    let text_x = rect.left() + 34.0;
                    ui.painter().text(
                        pos2(text_x, rect.center().y),
                        Align2::LEFT_CENTER,
                        "Configuración",
                        app.ui_bold(0.0),
                        title_color,
                    );

                    // Sin distintivo; la × aparece sólo con el mouse sobre la tarjeta.
                    let close_rect = widgets::close_rect_at(rect, rect.center().y);
                    let cresp = ui.interact(close_rect, id.with("close"), Sense::click());
                    if hovered {
                        widgets::paint_close(ui.painter(), close_rect, &th, cresp.hovered());
                    }
                    if cresp.clicked() {
                        settings_close = true;
                    } else if resp.clicked() {
                        settings_click = true;
                    }
                }

                // ------------------------------- reordenar / agrupar con arrastre
                if let Some(from) = drag_from {
                    let released = drag_released || !ui.input(|i| i.pointer.any_down());
                    if let Some(target) = center_target {
                        // Suelto en el centro: resaltado accent y agrupamos.
                        if released {
                            pending_group = Some((from, target));
                            app.tab_drag = None;
                        }
                    } else {
                        let to = drop_index(&row_rects, pointer);
                        // Línea indicadora de 2 px entre filas (antes de la fila
                        // destino, o al final de la lista). Configuración no cuenta.
                        let line = if let Some(&(_, r)) = row_rects.iter().find(|(i, _)| *i == to) {
                            Some(Rect::from_min_max(pos2(r.left(), r.top() - 2.0), pos2(r.right(), r.top())))
                        } else {
                            row_rects.last().map(|(_, r)| {
                                Rect::from_min_max(pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom() + 2.0))
                            })
                        };
                        if let Some(l) = line {
                            ui.painter().rect_filled(l, 0.0, th.accent);
                        }
                        if released {
                            pending_move = Some((from, to));
                        }
                    }
                }
            });

            // ------------------------------------------------------ acciones
            if let Some(id) = clicked {
                app.activate_tab_id(id);
            }
            if settings_click {
                app.settings_view = Some(app.settings_view.unwrap_or_default());
                app.settings_selected = true;
                app.focus_input = false;
            }
            if settings_close {
                app.close_settings();
            }
            if let Some((id, c)) = set_tab_color {
                if let Some(i) = app.tab_index(id) {
                    app.tabs[i].color = c;
                    app.mark_dirty();
                }
            }
            if let Some((wi, c)) = set_ws_color {
                if let Some(w) = app.workspaces.get_mut(wi) {
                    w.color = c;
                    app.mark_dirty();
                }
            }
            if let Some(id) = rename_tab {
                if let Some(i) = app.tab_index(id) {
                    let text = app.tab_title(&app.tabs[i]);
                    app.overlay = Overlay::RenameTab { index: i, text };
                }
            }
            if let Some(wi) = rename_ws {
                if let Some(w) = app.workspaces.get(wi) {
                    let text = w.name.clone();
                    app.overlay = Overlay::RenameWorkspace { index: wi, text };
                }
            }
            if let Some(wi) = ungroup_ws {
                app.ungroup_workspace(wi);
            }
            if let Some((id, act)) = menu_action {
                if let Some(i) = app.tab_index(id) {
                    app.active = i;
                    app.do_action(act, &ctx);
                }
            }
            if let Some(id) = close_tab {
                if let Some(i) = app.tab_index(id) {
                    app.close_tab(i, &ctx);
                }
            }
            if let Some(wi) = close_ws {
                app.close_workspace(wi, &ctx);
            }
            if let Some((from, to)) = pending_group {
                app.group_tabs(from, to);
            } else if let Some((from, to)) = pending_move {
                if let Some(from) = app.tab_index(from) {
                    move_tab(app, from, to);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_tab_index_keeps_the_active_tab() {
        // Mover la primera al final: la activa era la primera, ahora es la última.
        assert_eq!(move_tab_index(4, 0, 0, 4), 3);
        // La activa (índice 2) se desplaza una posición al subir la primera.
        assert_eq!(move_tab_index(4, 2, 0, 4), 1);
        // Mover la última al principio desplaza la activa una posición.
        assert_eq!(move_tab_index(4, 0, 3, 0), 1);
        // Sin movimiento y movimiento de una sola fila.
        assert_eq!(move_tab_index(4, 1, 1, 1), 1);
        assert_eq!(move_tab_index(4, 3, 2, 4), 2);
    }

    #[test]
    fn drop_index_uses_row_centers() {
        let rects = vec![
            (0, Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, ROW_H))),
            (1, Rect::from_min_size(pos2(0.0, ROW_H), vec2(20.0, ROW_H))),
            (2, Rect::from_min_size(pos2(0.0, ROW_H * 2.0), vec2(20.0, ROW_H))),
        ];
        assert_eq!(drop_index(&rects, Some(pos2(5.0, ROW_H * 0.5 - 5.0))), 0);
        assert_eq!(drop_index(&rects, Some(pos2(5.0, ROW_H + ROW_H * 0.5 - 7.0))), 1);
        assert_eq!(drop_index(&rects, Some(pos2(5.0, ROW_H * 2.0 + ROW_H * 0.5 + 2.0))), 3);
        assert_eq!(drop_index(&rects, None), 3);
    }
}
