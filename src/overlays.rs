//! Paleta de comandos, historial, completions, selector de temas y renombrar
//! pestaña, todos como paneles flotantes de una sola pieza, con el lenguaje
//! visual de las tarjetas de la barra lateral.

use egui::{Align2, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, vec2};

use crate::app::{ACTIONS, Action, App, Overlay, short_path};
use crate::model::SidebarSide;
use crate::context::{picker_boxes, picker_prompt, picker_prompt_text};
use crate::theme::{self, Theme};
use crate::widgets;

fn fuzzy(hay: &str, needle: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let h = hay.to_lowercase();
    let n = needle.to_lowercase();
    if let Some(pos) = h.find(&n) {
        return Some(1000 - pos as i32);
    }
    let mut it = h.chars();
    let mut score = 0;
    for c in n.chars() {
        let mut found = false;
        for hc in it.by_ref() {
            if hc == c {
                found = true;
                break;
            }
            score -= 1;
        }
        if !found {
            return None;
        }
    }
    Some(score)
}

/// Columna de texto de una fila, medida desde el borde de la lista.
const TEXT_X: f32 = widgets::FLOAT_TEXT_X;

/// Fila de lista: resaltado como una tarjeta de la barra lateral (radio 6, a
/// todo el ancho de la lista) y sin caret de selección.
fn row(ui: &mut egui::Ui, app: &App, r: Rect, selected: bool) -> (Rect, egui::Response) {
    let resp = ui.allocate_rect(r, Sense::click());
    widgets::float_row_bg(
        ui.painter(), &app.theme, r, selected,
        resp.hovered() && crate::listnav::hover_armed(ui.ctx()),
    );
    (r, resp)
}

/// Texto con coincidencias del query en acento bold. `to_ascii_lowercase`
/// mantiene los offsets de bytes alineados con el original.
fn paint_matched(ui: &mut egui::Ui, app: &App, x: f32, y: f32, text: &str, query: &str, color: Color32) -> f32 {
    let p = ui.painter();
    let font = app.ui_font(0.0);
    let base = font.clone();
    let lower: String = text.chars().map(|c| c.to_ascii_lowercase()).collect();
    let needle: String = query.chars().map(|c| c.to_ascii_lowercase()).collect();
    if needle.is_empty() || !lower.contains(&needle) {
        p.text(Pos2::new(x, y), Align2::LEFT_CENTER, text, font, color);
        return p.layout_no_wrap(text.to_string(), base, color).size().x;
    }
    let bold = app.ui_bold(0.0);
    let accent = app.theme.accent;
    let mut cx = x;
    let mut from = 0usize;
    let mut search = 0usize;
    while let Some(rel) = lower[search..].find(&needle) {
        let a = search + rel;
        let b = a + needle.len();
        if a > from {
            let seg = &text[from..a];
            p.text(Pos2::new(cx, y), Align2::LEFT_CENTER, seg, font.clone(), color);
            cx += p.layout_no_wrap(seg.to_string(), font.clone(), color).size().x;
        }
        let seg = &text[a..b];
        p.text(Pos2::new(cx, y), Align2::LEFT_CENTER, seg, bold.clone(), accent);
        cx += p.layout_no_wrap(seg.to_string(), bold.clone(), accent).size().x;
        from = b;
        search = b;
        if search >= lower.len() {
            break;
        }
    }
    if from < text.len() {
        let seg = &text[from..];
        p.text(Pos2::new(cx, y), Align2::LEFT_CENTER, seg, font.clone(), color);
        cx += p.layout_no_wrap(seg.to_string(), font, color).size().x;
    }
    cx
}

/// Backdrop de un flotante: atenúa lo que hay detrás y avisa de un clic
/// fuera del popup para que quien lo abrió pueda cerrarlo. En temas oscuros
/// use alpha 140; en claros, 70 (un velo más suave para no perder legibilidad).
fn backdrop_in(ctx: &egui::Context, id: Id, rect: Rect, dark: bool) -> bool {
    let mut clicked = false;
    egui::Area::new(id)
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(if dark { 140 } else { 70 }));
            clicked = resp.clicked();
        });
    clicked
}

/// Backdrop de paleta/temas: cubre toda la ventana.
fn backdrop(ctx: &egui::Context, dark: bool) -> bool {
    backdrop_in(ctx, Id::new("backdrop"), ctx.content_rect(), dark)
}

/// Backdrop de los selectores anclados: cubre sólo el panel enfocado, para
/// que el divisor y los demás paneles sigan legibles.
pub(crate) fn picker_backdrop(app: &App, ctx: &egui::Context) -> bool {
    let rect = app
        .tabs
        .get(app.active)
        .and_then(|t| app.pane_rects.get(&t.focused).copied())
        .unwrap_or_else(|| ctx.content_rect());
    backdrop_in(ctx, Id::new("picker_backdrop"), rect, app.theme.dark)
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    crate::listnav::track_pointer(ctx, overlay_key(app));
    match &app.overlay {
        Overlay::None => {}
        Overlay::Palette { .. } => palette(app, ctx),
        Overlay::History { .. } => history_menu(app, ctx),
        Overlay::Completions { .. } => completions_menu(app, ctx),
        // El modal antiguo ya no se dibuja: `App::ui` redirige este overlay
        // a la pestaña de configuración al empezar el cuadro.
        Overlay::Settings { .. } => {}
        Overlay::Themes { .. } => themes(app, ctx),
        Overlay::RenameTab { .. } => rename(app, ctx),
        Overlay::RenameWorkspace { .. } => rename_workspace(app, ctx),
        Overlay::StartCommand { .. } => start_command(app, ctx),
        _ => {}
    }
    crate::context::pickers(app, ctx);
}

/// Identifica el flotante abierto (y, en los selectores, cuándo se abrió) para
/// desarmar el resaltado por puntero al abrir uno nuevo.
fn overlay_key(app: &App) -> u64 {
    if matches!(app.overlay, Overlay::None) {
        return 0;
    }
    let tag = format!("{:?}", std::mem::discriminant(&app.overlay));
    let mut h: u64 = 1469598103934665603;
    for b in tag.bytes().chain(app.picker_opened_frame.to_le_bytes()) {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    h | 1
}

fn palette(app: &mut App, ctx: &egui::Context) {
    if backdrop(ctx, app.theme.dark) {
        app.overlay = Overlay::None;
        app.focus_input = true;
        return;
    }
    let row_h = widgets::float_row_h(ctx, app);
    let overhead = widgets::float_overhead(ctx, app);
    let side = app.settings.sidebar_side;
    let Overlay::Palette { query, selected } = &mut app.overlay else { return };
    // Sólo se ofrece mover la barra hacia el lado donde no está.
    let mut items: Vec<(i32, usize)> = ACTIONS
        .iter()
        .enumerate()
        .filter(|(_, a)| match a.action {
            Action::MoveSidebarRight => side == SidebarSide::Left,
            Action::MoveSidebarLeft => side == SidebarSide::Right,
            _ => true,
        })
        .filter_map(|(i, a)| fuzzy(a.name, query).map(|s| (s, i)))
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let n = items.len();
    let nav = crate::listnav::read(ctx, query.is_empty());
    if nav.step.is_some() {
        crate::listnav::disarm_hover(ctx);
    }
    *selected = nav.apply(*selected, n, crate::listnav::page_rows(ctx));
    let (enter, esc, moved) = (nav.choose, nav.esc, nav.step.is_some());
    let mut run: Option<Action> = None;
    if enter {
        run = items.get(*selected).map(|&(_, i)| ACTIONS[i].action);
    }
    let th = app.theme.clone();
    let screen = ctx.content_rect();
    let width = (screen.width() * 0.60).min(760.0).max(360.0);
    let rows = n.min(10);
    let height = (overhead + rows as f32 * row_h)
        .min(screen.height() * 0.7);
    let x = screen.center().x - width / 2.0;
    let y = screen.top() + screen.height() * 0.15;
    let sel = *selected;
    let mut clicked: Option<Action> = None;
    let mut q = query.clone();
    let a: &App = app;
    egui::Area::new(Id::new("palette"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let count = format!("{}/{}", if n == 0 { 0 } else { sel + 1 }, n);
            let boxes = picker_boxes(
                ui, a, outer, "Comandos", Some(&count), n, false, None,
            );
            picker_prompt(a, ui, boxes.prompt, &mut q, "Buscar un comando…", Id::new("palette_q"));
            ui.scope_builder(UiBuilder::new().max_rect(boxes.results), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::ScrollArea::vertical()
                    .id_salt("palette_rows")
                    .max_height(boxes.results.height())
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (row_i, &(_, i)) in items.iter().enumerate() {
                            let act = &ACTIONS[i];
                            let r = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                            let (rr, resp) = row(ui, a, r, row_i == sel);
                            if row_i == sel && moved {
                                ui.scroll_to_rect(rr, None);
                            }
                            if !act.keys.is_empty() {
                                let keys = crate::widgets::shortcut_label(act.keys);
                                let kw = ui.painter().layout_no_wrap(keys.to_string(), a.ui_font(-1.0), th.muted()).size().x;
                                let max_text = rr.width() - kw - 24.0;
                                let shown = if ui.painter().layout_no_wrap(act.name.to_string(), a.ui_font(0.0), th.foreground).size().x > max_text {
                                    crate::widgets::truncate_left(ui.painter(), act.name, a.ui_font(0.0), th.foreground, max_text)
                                } else { act.name.to_string() };
                                paint_matched(ui, a, rr.left() + TEXT_X, rr.center().y, &shown, &q, th.foreground);
                                ui.painter().text(
                                    rr.right_center() - vec2(widgets::FLOAT_INNER_PAD_X, 0.0),
                                    Align2::RIGHT_CENTER,
                                    &keys,
                                    a.ui_font(-1.0),
                                    th.muted(),
                                );
                            } else {
                                paint_matched(ui, a, rr.left() + TEXT_X, rr.center().y, act.name, &q, th.foreground);
                            }
                            if resp.clicked() {
                                clicked = Some(act.action);
                            }
                        }
                        if items.is_empty() {
                            ui.painter().text(
                                boxes.results.center(),
                                Align2::CENTER_CENTER,
                                "No hay comandos que coincidan",
                                a.ui_font(0.0),
                                th.muted(),
                            );
                        }
                    });
            });
        });
    if let Overlay::Palette { query, selected } = &mut app.overlay {
        if *query != q {
            *selected = 0;
        }
        *query = q;
    }
    if esc {
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
    if let Some(act) = run.or(clicked) {
        app.overlay = Overlay::None;
        app.focus_input = true;
        app.do_action(act, ctx);
    }
}

const HISTORY_MAX_ROWS: usize = 10;
const COMPLETION_MAX_ROWS: usize = 8;
const MENU_MIN_WIDTH: f32 = 320.0;
const MENU_MAX_WIDTH: f32 = 720.0;

/// Rect del popup calculado sólo con el panel enfocado y el borde superior del
/// input: el ancho no depende del contenido ni de cuántas veces se haya abierto.
fn menu_rect(pane: Rect, input_top: f32, rows: usize, row_h: f32, max_rows: usize, overhead: f32) -> Rect {
    let width = (pane.width() - 32.0).clamp(MENU_MIN_WIDTH, MENU_MAX_WIDTH);
    let shown = rows.clamp(1, max_rows) as f32;
    let height = shown * row_h + overhead;
    let left = pane.left() + 16.0;
    let bottom = input_top - 8.0;
    Rect::from_min_max(Pos2::new(left, bottom - height), Pos2::new(left + width, bottom))
}

fn history_menu_rect(pane: Rect, input_top: f32, rows: usize, row_h: f32, overhead: f32) -> Rect {
    menu_rect(pane, input_top, rows, row_h, HISTORY_MAX_ROWS, overhead)
}

fn completions_menu_rect(pane: Rect, input_top: f32, rows: usize, row_h: f32, overhead: f32) -> Rect {
    menu_rect(pane, input_top, rows, row_h, COMPLETION_MAX_ROWS, overhead)
}

/// Panel enfocado del cuadro actual y borde superior de su área de input.
fn menu_anchor(app: &App, ctx: &egui::Context) -> (Rect, f32) {
    let fallback = ctx.content_rect();
    let pane = app
        .tabs
        .get(app.active)
        .and_then(|t| app.pane_rects.get(&t.focused).copied())
        .or(app.input_anchor)
        .unwrap_or(fallback);
    let input_top = app.input_anchor.map(|a| a.top()).unwrap_or_else(|| pane.bottom() - 60.0);
    (pane, input_top)
}

fn history_menu(app: &mut App, ctx: &egui::Context) {
    let th = app.theme.clone();
    let input = app.focused_pane().map(|p| p.input.clone()).unwrap_or_default();
    let Overlay::History { selected, .. } = &app.overlay else { return };
    let selected = *selected;
    let entries: Vec<_> = app.history.search(&input, app.settings.import_shell_history).into_iter().take(500).cloned().collect();
    let (pane, input_top) = menu_anchor(app, ctx);
    let row_h = widgets::float_row_h(ctx, app);
    let overhead = widgets::float_overhead(ctx, app);
    let r = history_menu_rect(pane, input_top, entries.len(), row_h, overhead);
    let mut pick: Option<String> = None;
    let a: &App = app;
    egui::Area::new(Id::new("history_menu"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(r.left_bottom())
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(r.size(), Sense::hover());
            let count = format!("{}/{}", if entries.is_empty() { 0 } else { selected + 1 }, entries.len());
            let boxes = picker_boxes(
                ui,
                a,
                outer,
                "Historial",
                Some(&count),
                entries.len(),
                false,
                None,
            );
            picker_prompt_text(a, ui, boxes.prompt, &input, "Filtrar historial…");
            ui.scope_builder(UiBuilder::new().max_rect(boxes.results), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(boxes.results.height())
                    .stick_to_bottom(true)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // Oldest at the top, newest (selected = 0) at the bottom.
                        for (i, e) in entries.iter().enumerate().rev() {
                            let row_rect = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                            let (rect, resp) = row(ui, a, row_rect, i == selected);
                            if i == selected {
                                ui.scroll_to_rect(rect, None);
                            }
                            let dot = match e.exit_code {
                                Some(0) => th.success(),
                                Some(_) => th.error(),
                                None => th.faint(),
                            };
                            ui.painter().circle_filled(rect.left_center() + vec2(widgets::FLOAT_ICON_CX, 0.0), 3.0, dot);
                            let line = e.command.replace('\n', " ⏎ ");
                            let g = ui.painter().layout_no_wrap(line, a.font(), th.foreground);
                            let right_w = 170.0 + widgets::FLOAT_INNER_PAD_X;
                            let clip = Rect::from_min_max(
                                Pos2::new(rect.left() + TEXT_X, rect.top()),
                                Pos2::new(rect.right() - right_w, rect.bottom()),
                            );
                            ui.painter().with_clip_rect(clip).galley(
                                Pos2::new(rect.left() + TEXT_X, rect.center().y - g.size().y / 2.0),
                                g,
                                th.foreground,
                            );
                            let when = if e.ts > 0 {
                                chrono::DateTime::from_timestamp_millis(e.ts)
                                    .map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            };
                            let right = if e.cwd.is_empty() { when } else { format!("{}  {}", short_path(&e.cwd), when) };
                            ui.painter().with_clip_rect(rect).text(
                                rect.right_center() - vec2(widgets::FLOAT_INNER_PAD_X, 0.0),
                                Align2::RIGHT_CENTER,
                                right,
                                a.ui_font(-2.0),
                                th.faint(),
                            );
                            if resp.clicked() {
                                pick = Some(e.command.clone());
                            }
                        }
                        if entries.is_empty() {
                            ui.painter().text(
                                boxes.results.center(),
                                Align2::CENTER_CENTER,
                                "Sin coincidencias en el historial",
                                a.ui_font(0.0),
                                th.muted(),
                            );
                        }
                    });
            });
        });
    if let Some(c) = pick {
        if let Some(p) = app.focused_pane() {
            p.input = c;
        }
        app.cursor_to_end = true;
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

fn completions_menu(app: &mut App, ctx: &egui::Context) {
    let th = app.theme.clone();
    let Overlay::Completions { items, selected, replace_from } = &app.overlay else { return };
    let (items, selected, from) = (items.clone(), *selected, *replace_from);
    let (pane, input_top) = menu_anchor(app, ctx);
    let row_h = widgets::float_row_h(ctx, app);
    let r = completions_menu_rect(
        pane,
        input_top,
        items.len(),
        row_h,
        widgets::float_plain_overhead(ctx, app),
    );
    let mut pick: Option<String> = None;
    let q = app.focused_pane().map(|p| p.input.clone()).unwrap_or_default();
    let a: &App = app;
    egui::Area::new(Id::new("completions"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(r.left_bottom())
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(r.size(), Sense::hover());
            let count = format!("{}/{}", if items.is_empty() { 0 } else { selected + 1 }, items.len());
            // Panel único: cabecera con título y conteo, y la lista debajo.
            widgets::float_panel(ui.painter(), &th, outer);
            let pad = widgets::FLOAT_PAD;
            let inner = Rect::from_min_max(
                Pos2::new(outer.left() + pad, outer.top() + pad),
                Pos2::new(outer.right() - pad, outer.bottom() - pad),
            );
            let header = Rect::from_min_max(
                inner.left_top(),
                Pos2::new(inner.right(), inner.top() + widgets::float_header_h(ctx, a)),
            );
            widgets::float_header(ui, a, header, "Completado", Some(&count), None);
            widgets::hsep(ui.painter(), inner.left(), inner.right(), header.bottom() + 0.5, &th);
            let rows_r = Rect::from_min_max(
                Pos2::new(inner.left(), header.bottom() + widgets::FLOAT_GAP + widgets::FLOAT_INNER_PAD_Y),
                Pos2::new(inner.right(), inner.bottom() - widgets::FLOAT_INNER_PAD_Y),
            );
            ui.scope_builder(UiBuilder::new().max_rect(rows_r), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(rows_r.height())
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, it) in items.iter().enumerate() {
                            let row_rect = Rect::from_min_size(ui.cursor().min, vec2(rows_r.width(), row_h));
                            let (rect, resp) = row(ui, a, row_rect, i == selected);
                            if i == selected {
                                ui.scroll_to_rect(rect, None);
                            }
                            let color = if it.ends_with('/') { th.ansi[4] } else { th.foreground };
                            paint_matched(ui, a, rect.left() + TEXT_X, rect.center().y, it, &q, color);
                            if resp.clicked() {
                                pick = Some(it.clone());
                            }
                        }
                        if items.is_empty() {
                            ui.painter().text(
                                rows_r.center(),
                                Align2::CENTER_CENTER,
                                "Sin coincidencias",
                                a.ui_font(0.0),
                                th.muted(),
                            );
                        }
                    });
            });
        });
    if let Some(it) = pick {
        if let Some(p) = app.focused_pane() {
            p.input.truncate(from);
            p.input.push_str(&it);
        }
        app.cursor_to_end = true;
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

fn themes(app: &mut App, ctx: &egui::Context) {
    let (mut selected, mut query, original) = match &app.overlay {
        Overlay::Themes { selected, query, original } => (*selected, query.clone(), original.clone()),
        _ => return,
    };
    if backdrop(ctx, app.theme.dark) {
        app.preview_theme(&original, ctx);
        app.overlay = Overlay::None;
        app.focus_input = true;
        return;
    }

    let all = theme::themes();
    let q = query.trim().to_lowercase();
    let filtered: Vec<&Theme> = all
        .iter()
        .filter(|t| {
            q.is_empty()
                || t.name.to_lowercase().contains(&q)
                || theme::display_name(t.name).to_lowercase().contains(&q)
        })
        .collect();
    if filtered.is_empty() {
        selected = 0;
    } else if selected >= filtered.len() {
        selected = filtered.len() - 1;
    }

    let nav = crate::listnav::read(ctx, query.is_empty());
    let (enter, esc) = (nav.choose, nav.esc);
    let before = selected;
    if nav.step.is_some() {
        crate::listnav::disarm_hover(ctx);
    }
    selected = nav.apply(selected, filtered.len(), crate::listnav::page_rows(ctx));
    let moved = selected != before && !filtered.is_empty();
    if moved {
        app.preview_theme(filtered[selected].name, ctx);
    }
    if let Overlay::Themes { selected: s, query: qq, .. } = &mut app.overlay {
        *s = selected;
        *qq = query.clone();
    }

    let sel = selected;
    let th = app.theme.clone();
    let screen = ctx.content_rect();
    let width = (screen.width() * 0.62).min(720.0).max(480.0);
    let rows = filtered.len().min(10);
    let row_h = widgets::float_row_h(ctx, app);
    let height = (widgets::float_overhead(ctx, app) + rows as f32 * row_h)
        .min(screen.height() * 0.7);
    let x = screen.center().x - width / 2.0;
    let y = screen.top() + screen.height() * 0.15;
    let mut clicked: Option<usize> = None;
    let mut selected_rect = None;
    let a: &App = app;
    egui::Area::new(Id::new("themes"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let count = format!("{}/{}", if filtered.is_empty() { 0 } else { sel + 1 }, filtered.len());
            let boxes = picker_boxes(
                ui,
                a,
                outer,
                "Temas",
                Some(&count),
                filtered.len(),
                true,
                None,
            );
            picker_prompt(a, ui, boxes.prompt, &mut query, "Buscar temas…", Id::new("themes_query"));
            ui.scope_builder(UiBuilder::new().max_rect(boxes.results), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::ScrollArea::vertical()
                    .id_salt("themes_rows")
                    .max_height(boxes.results.height())
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, t) in filtered.iter().enumerate() {
                            let r = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                            let (rr, resp) = row(ui, a, r, i == sel);
                            if i == sel {
                                selected_rect = Some(rr);
                            }
                            let sw = Rect::from_min_size(rr.left_top() + vec2(TEXT_X, 3.0), vec2(34.0, 20.0));
                            ui.painter().rect_filled(sw, 0.0, t.background);
                            ui.painter().rect_stroke(sw, 0.0, Stroke::new(1.0, th.border()), StrokeKind::Inside);
                            ui.painter().circle_filled(sw.center() - vec2(7.0, 0.0), 3.5, t.accent);
                            ui.painter().circle_filled(sw.center() + vec2(7.0, 0.0), 3.5, t.foreground);
                            paint_matched(
                                ui, a,
                                rr.left() + TEXT_X + 44.0, rr.center().y,
                                &theme::display_name(t.name), &query, th.foreground,
                            );
                            if t.name == th.name {
                                ui.painter().text(
                                    rr.right_center() - vec2(widgets::FLOAT_INNER_PAD_X, 0.0),
                                    Align2::RIGHT_CENTER, "●", a.ui_font(0.0), th.ansi[2],
                                );
                            }
                            if resp.clicked() {
                                clicked = Some(i);
                            }
                        }
                        if filtered.is_empty() {
                            ui.painter().text(
                                boxes.results.center(),
                                Align2::CENTER_CENTER,
                                "No hay temas que coincidan.",
                                a.ui_font(0.0),
                                th.muted(),
                            );
                        }
                    });
            });
            // Vista previa en vivo del tema seleccionado.
            if let (Some(t), Some(prev)) = (filtered.get(sel), boxes.preview) {
                let p = ui.painter();
                let pad = widgets::FLOAT_INNER_PAD_X;
                let sample = Rect::from_min_size(
                    Pos2::new(prev.left() + pad, prev.top()),
                    vec2(prev.width() - 2.0 * pad, (prev.height() - 2.0 * pad).min(96.0)),
                );
                p.rect_filled(sample, 0.0, t.background);
                p.rect_stroke(sample, 0.0, Stroke::new(1.0, th.border()), StrokeKind::Inside);
                let prompt_pos = Pos2::new(sample.left() + 6.0, sample.top() + 13.0);
                p.text(prompt_pos, Align2::LEFT_CENTER, "> ", a.ui_font(0.0), t.accent);
                p.text(
                    prompt_pos + vec2(12.0, 0.0), Align2::LEFT_CENTER,
                    "echo listo", a.ui_font(0.0), t.foreground,
                );
                p.text(
                    Pos2::new(sample.left() + 6.0, sample.top() + 31.0),
                    Align2::LEFT_CENTER, "✓ ok   ✗ err   ● node", a.ui_font(-1.0), t.ansi[2],
                );
                p.text(
                    Pos2::new(sample.left() + 6.0, sample.top() + 47.0),
                    Align2::LEFT_CENTER, "abc 123 ~/proyecto", a.ui_font(-1.0), t.muted(),
                );
                let mut y = sample.bottom() + 16.0;
                for (label, color) in [
                    ("accent", t.accent), ("foreground", t.foreground),
                    ("surface", t.surface()), ("border", t.border()),
                ] {
                    if y + 14.0 > prev.bottom() { break; }
                    p.rect_filled(Rect::from_min_size(Pos2::new(prev.left() + 6.0, y - 4.0), vec2(10.0, 10.0)), 0.0, color);
                    p.text(Pos2::new(prev.left() + 22.0, y), Align2::LEFT_CENTER, label, a.ui_font(-2.0), th.muted());
                    y += 16.0;
                }
            }
            if moved {
                if let Some(r) = selected_rect {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
            }
        });
    if let Overlay::Themes { query: qq, .. } = &mut app.overlay {
        *qq = query;
    }
    let commit = clicked.or(if enter && !filtered.is_empty() { Some(sel) } else { None });
    if let Some(i) = commit {
        app.set_theme(filtered[i].name, ctx);
        app.overlay = Overlay::None;
        app.focus_input = true;
    } else if esc {
        app.preview_theme(&original, ctx);
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

fn rename(app: &mut App, ctx: &egui::Context) {
    let Overlay::RenameTab { index, text } = &mut app.overlay else { return };
    let index = *index;
    let mut t = text.clone();
    let screen = ctx.content_rect();
    let (enter, esc) = ctx.input_mut(|i| (
        i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab),
        i.consume_key(Modifiers::NONE, Key::Escape),
    ));
    let width = 420.0_f32.min(screen.width() - 24.0);
    let height = widgets::float_form_h(ctx, app);
    let x = screen.center().x - width / 2.0;
    let y = screen.top() + screen.height() * 0.22;
    let a: &App = app;
    let th = app.theme.clone();
    egui::Area::new(Id::new("rename"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            // Panel con cabecera, buscador y pie: una sola pieza, sin cajas.
            widgets::float_panel(ui.painter(), &th, outer);
            let pad = widgets::FLOAT_PAD;
            let header = Rect::from_min_max(
                Pos2::new(outer.left() + pad, outer.top() + pad),
                Pos2::new(outer.right() - pad, outer.top() + pad + widgets::float_header_h(ctx, a)),
            );
            widgets::float_header(ui, a, header, "Renombrar", None, None);
            let search_top = header.bottom() + widgets::FLOAT_GAP;
            let search = Rect::from_min_max(
                Pos2::new(outer.left() + pad, search_top),
                Pos2::new(outer.right() - pad, search_top + widgets::float_prompt_box_h(ctx, a)),
            );
            // Una sola regla: la del pie (sin otra pegada bajo el campo).
            let foot_top = outer.bottom() - pad - widgets::float_footer_h(ctx, a);
            let foot = Rect::from_min_max(
                Pos2::new(outer.left() + pad, foot_top),
                Pos2::new(outer.right() - pad, outer.bottom() - pad),
            );
            widgets::float_footer(ui, a, foot, "", &["↵/⇥ guardar · vacío restablece · esc cancelar", "↵ guardar · esc cancelar"]);
            picker_prompt(a, ui, search, &mut t, "Nombre de la pestaña…", Id::new("rename_tab"));
        });
    if let Overlay::RenameTab { text, .. } = &mut app.overlay {
        *text = t.clone();
    }
    if enter {
        if let Some(tab) = app.tabs.get_mut(index) {
            tab.custom_title = if t.trim().is_empty() { None } else { Some(t.trim().to_string()) };
        }
        app.mark_dirty();
        app.overlay = Overlay::None;
        app.focus_input = true;
    } else if esc {
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

fn rename_workspace(app: &mut App, ctx: &egui::Context) {
    let Overlay::RenameWorkspace { index, text } = &mut app.overlay else { return };
    let index = *index;
    let mut t = text.clone();
    let screen = ctx.content_rect();
    let (enter, esc) = ctx.input_mut(|i| (
        i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab),
        i.consume_key(Modifiers::NONE, Key::Escape),
    ));
    let width = 420.0_f32.min(screen.width() - 24.0);
    let height = widgets::float_form_h(ctx, app);
    let x = screen.center().x - width / 2.0;
    let y = screen.top() + screen.height() * 0.22;
    let a: &App = app;
    let th = app.theme.clone();
    egui::Area::new(Id::new("rename_workspace"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            widgets::float_panel(ui.painter(), &th, outer);
            let pad = widgets::FLOAT_PAD;
            let header = Rect::from_min_max(
                Pos2::new(outer.left() + pad, outer.top() + pad),
                Pos2::new(outer.right() - pad, outer.top() + pad + widgets::float_header_h(ctx, a)),
            );
            widgets::float_header(ui, a, header, "Renombrar workspace", None, None);
            let search_top = header.bottom() + widgets::FLOAT_GAP;
            let search = Rect::from_min_max(
                Pos2::new(outer.left() + pad, search_top),
                Pos2::new(outer.right() - pad, search_top + widgets::float_prompt_box_h(ctx, a)),
            );
            // Una sola regla: la del pie (sin otra pegada bajo el campo).
            let foot_top = outer.bottom() - pad - widgets::float_footer_h(ctx, a);
            let foot = Rect::from_min_max(
                Pos2::new(outer.left() + pad, foot_top),
                Pos2::new(outer.right() - pad, outer.bottom() - pad),
            );
            widgets::float_footer(ui, a, foot, "", &["↵/⇥ guardar · vacío restablece · esc cancelar", "↵ guardar · esc cancelar"]);
            picker_prompt(
                a, ui, search, &mut t, "Nombre del workspace…", Id::new("rename_workspace_input"),
            );
        });
    if let Overlay::RenameWorkspace { text, .. } = &mut app.overlay {
        *text = t.clone();
    }
    if enter {
        if let Some(w) = app.workspaces.get_mut(index) {
            w.name = if t.trim().is_empty() { format!("Espacio {}", index + 1) } else { t.trim().to_string() };
        }
        app.mark_dirty();
        app.overlay = Overlay::None;
        app.focus_input = true;
    } else if esc {
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

/// Editor del comando de inicio de una pestaña (lo que «Levantar todo» ejecuta).
fn start_command(app: &mut App, ctx: &egui::Context) {
    let Overlay::StartCommand { index, text } = &mut app.overlay else { return };
    let index = *index;
    let mut t = text.clone();
    let screen = ctx.content_rect();
    let (enter, esc) = ctx.input_mut(|i| (
        i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab),
        i.consume_key(Modifiers::NONE, Key::Escape),
    ));
    let width = 420.0_f32.min(screen.width() - 24.0);
    let height = widgets::float_form_h(ctx, app);
    let x = screen.center().x - width / 2.0;
    let y = screen.top() + screen.height() * 0.22;
    let a: &App = app;
    let th = app.theme.clone();
    egui::Area::new(Id::new("start_command"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            widgets::float_panel(ui.painter(), &th, outer);
            let pad = widgets::FLOAT_PAD;
            let header = Rect::from_min_max(
                Pos2::new(outer.left() + pad, outer.top() + pad),
                Pos2::new(outer.right() - pad, outer.top() + pad + widgets::float_header_h(ctx, a)),
            );
            widgets::float_header(ui, a, header, "Comando de inicio", None, None);
            let search_top = header.bottom() + widgets::FLOAT_GAP;
            let search = Rect::from_min_max(
                Pos2::new(outer.left() + pad, search_top),
                Pos2::new(outer.right() - pad, search_top + widgets::float_prompt_box_h(ctx, a)),
            );
            let foot_top = outer.bottom() - pad - widgets::float_footer_h(ctx, a);
            let foot = Rect::from_min_max(
                Pos2::new(outer.left() + pad, foot_top),
                Pos2::new(outer.right() - pad, outer.bottom() - pad),
            );
            widgets::float_footer(ui, a, foot, "", &["↵/⇥ guardar · vacío quita · esc cancelar", "↵ guardar · esc cancelar"]);
            picker_prompt(a, ui, search, &mut t, "Comando que levanta esta pestaña…", Id::new("start_command_input"));
        });
    if let Overlay::StartCommand { text, .. } = &mut app.overlay {
        *text = t.clone();
    }
    if enter {
        if let Some(tab) = app.tabs.get_mut(index) {
            tab.start_command = Some(t.trim().to_string()).filter(|c| !c.is_empty());
        }
        app.mark_dirty();
        app.overlay = Overlay::None;
        app.focus_input = true;
    } else if esc {
        app.overlay = Overlay::None;
        app.focus_input = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(x: f32, width: f32) -> Rect {
        Rect::from_min_size(Pos2::new(x, 40.0), vec2(width, 700.0))
    }

    #[test]
    fn historia_menu_ancho_estable_y_dentro_de_limites() {
        let ancho = pane(0.0, 1200.0);
        let row_h = 26.0;
        let overhead = 100.0;
        let primero = history_menu_rect(ancho, 700.0, 10, row_h, overhead);
        let segundo = history_menu_rect(ancho, 700.0, 1, row_h, overhead);
        assert_eq!(primero.width(), segundo.width(), "el ancho no depende del número de entradas");
        assert!(primero.width() >= MENU_MIN_WIDTH && primero.width() <= MENU_MAX_WIDTH);
        assert_eq!(primero.width(), MENU_MAX_WIDTH);
        assert_eq!(history_menu_rect(pane(0.0, 400.0), 700.0, 3, row_h, overhead).width(), 368.0);
        assert_eq!(history_menu_rect(pane(0.0, 80.0), 700.0, 3, row_h, overhead).width(), MENU_MIN_WIDTH);
        let otro_panel = history_menu_rect(pane(500.0, 1200.0), 700.0, 10, row_h, overhead);
        assert_eq!(otro_panel.width(), primero.width());
        assert_eq!(otro_panel.left(), 516.0);
        assert_eq!(primero.bottom(), 692.0, "el borde inferior queda 8px sobre el input");
    }
}
