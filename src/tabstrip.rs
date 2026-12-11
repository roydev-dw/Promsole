//! Fila de pestañas de un workspace, estilo tabline de Neovim: arriba del
//! área principal (a la derecha de la barra lateral), bajo la barra de título.
//! Se muestra siempre que la pestaña activa pertenece a un workspace (aunque
//! tenga una sola pestaña). Pestañas tipo "carpeta": la activa se funde con el
//! contenido y la línea base corre a todo el ancho salvo bajo ella.

use crate::widgets::TipExt;
use egui::scroll_area::ScrollSource;
use egui::{Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, vec2};

use crate::app::App;
use crate::icons;
use crate::theme;
use crate::widgets;
use crate::workspaces;

/// Alto de la fila.
pub const HEIGHT: f32 = 34.0;
const PLUS_W: f32 = 28.0;
/// Radio de las esquinas superiores de las pestañas.
const RADIUS: f32 = 6.0;
/// Aire sobre las pestañas.
pub const TOP_GAP: f32 = 4.0;
const PAD_X: f32 = 12.0;
const GAP: f32 = 8.0;
const ICON_W: f32 = 16.0;
const CLOSE_W: f32 = 16.0;
const MIN_W: f32 = 110.0;
const MAX_W: f32 = 240.0;
const EDGE_PAD: f32 = 8.0;
const FADE_W: f32 = 28.0;

enum FadeSide {
    Left,
    Right,
}

/// Dibuja la fila en `strip` y atiende clics, clic medio, ×, menú contextual
/// y el botón +. El rectángulo lo reserva quien arma el layout principal.
pub fn tabstrip(app: &mut App, ui: &mut egui::Ui, strip: Rect) {
    app.sync_workspace_active();
    let Some(wi) = app.workspace_of_active() else { return };
    let active_id = workspaces::active_tab_id(&app.workspaces, wi);
    let ids: Vec<u64> = app.workspaces[wi].tabs.clone();
    if ids.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let th = app.theme.clone();
    let mut clicked: Option<u64> = None;
    let mut close: Option<u64> = None;
    let mut ungroup: Option<u64> = None;
    let mut rename: Option<u64> = None;
    let mut plus = false;
    let mut pending_move: Option<(u64, usize)> = None;

    // Títulos: exactamente los mismos que muestra la tarjeta de la barra lateral.
    let font = app.ui_font(-1.0);
    let titles: Vec<String> = ids
        .iter()
        .map(|&id| {
            app.tabs
                .iter()
                .find(|t| t.id == id)
                .map(|tab| {
                    let cwd = app.panes.get(&tab.focused).map(|p| p.cwd_string()).unwrap_or_default();
                    let path = crate::app::short_path(&cwd);
                    crate::sidebar::row_title(app, tab, &path, &cwd)
                })
                .unwrap_or_else(|| "Terminal".to_string())
        })
        .collect();

    // Ancho según contenido: 12 px de padding a cada lado, icono, título y ×.
    let fixed = 2.0 * PAD_X + ICON_W + 2.0 * GAP + CLOSE_W;
    let natural: Vec<f32> = titles
        .iter()
        .map(|title| {
            let tw = ui.painter().layout_no_wrap(title.clone(), font.clone(), th.foreground).size().x;
            (tw + fixed).clamp(MIN_W, MAX_W)
        })
        .collect();
    let budget = (strip.width() - PLUS_W - 2.0 * EDGE_PAD).max(0.0);
    let widths = fit_widths(&natural, budget);
    let content_w: f32 = widths.iter().sum();
    let overflows = content_w > budget + 0.5;
    let viewport = Rect::from_min_max(
        egui::pos2(strip.left() + EDGE_PAD, strip.top()),
        egui::pos2(strip.left() + EDGE_PAD + content_w.min(budget), strip.bottom()),
    );

    let strip_bg = theme::mix(th.surface(), th.background, 0.35);
    ui.painter().rect_filled(strip, 0.0, strip_bg);

    let finish_marks = app.finish_marks.clone();
    let workspace_id = app.workspaces[wi].id;
    let last_active_key = Id::new(("strip_last_active", workspace_id));
    let active_changed = ctx.data_mut(|d| {
        let changed = d.get_temp::<Option<u64>>(last_active_key) != Some(active_id);
        d.insert_temp(last_active_key, active_id);
        changed
    });

    let drag_key = Id::new(("strip_drag", workspace_id));
    let drag_from: Option<u64> = ctx.data_mut(|d| d.get_temp::<u64>(drag_key));
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(viewport)
            .layout(egui::Layout::left_to_right(egui::Align::Min)),
    );
    strip_ui.style_mut().always_scroll_the_only_direction = true;
    let border = Stroke::new(1.0, th.border());
    let top_round = egui::CornerRadius { nw: RADIUS as u8, ne: RADIUS as u8, sw: 0, se: 0 };
    let scroll = egui::ScrollArea::horizontal()
        .id_salt(("strip_scroll", workspace_id))
        .auto_shrink([false, false])
        .scroll_source(ScrollSource::MOUSE_WHEEL | ScrollSource::SCROLL_BAR)
        .show(&mut strip_ui, |ui| {
            let (content, _) = ui.allocate_exact_size(vec2(content_w, viewport.height()), Sense::hover());
            let mut rects = Vec::with_capacity(widths.len());
            let mut x = content.left();
            for &w in &widths {
                rects.push(Rect::from_min_max(
                    egui::pos2(x, strip.top() + TOP_GAP),
                    egui::pos2(x + w, strip.bottom()),
                ));
                x += w;
            }
            let p = ui.painter().clone();
            let strip_dragging = drag_from.filter(|id| ids.contains(id)).is_some();
            let mut active_rect = None;
            for (i, (&id, &tr)) in ids.iter().zip(rects.iter()).enumerate() {
                let resp = ui.interact(tr, Id::new(("strip_tab", id)), Sense::click_and_drag());
                let dragging = drag_from == Some(id) || resp.dragged();
                if dragging {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if resp.drag_started() {
                    ctx.data_mut(|d| d.insert_temp::<u64>(drag_key, id));
                }
                if resp.drag_stopped() {
                    ctx.data_mut(|d| d.remove::<u64>(drag_key));
                    pending_move = Some((id, strip_drop_index(&rects, pointer)));
                }
                let hovered = ui.rect_contains_pointer(tr);
                let active = Some(id) == active_id;
                if active {
                    active_rect = Some(tr);
                    // Fondo = fondo del panel; borde 1 px arriba/izquierda/derecha.
                    p.rect_filled(tr, top_round, th.background);
                    let l = tr.left() + 0.5;
                    let r = tr.right() - 0.5;
                    let t = tr.top() + 0.5;
                    let mut pts = vec![egui::pos2(l, tr.bottom())];
                    let steps = 6;
                    for k in 0..=steps {
                        let a = std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32;
                        pts.push(egui::pos2(l + RADIUS - RADIUS * a.cos(), t + RADIUS - RADIUS * a.sin()));
                    }
                    for k in 0..=steps {
                        let a = std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32;
                        pts.push(egui::pos2(r - RADIUS + RADIUS * a.sin(), t + RADIUS - RADIUS * a.cos()));
                    }
                    pts.push(egui::pos2(r, tr.bottom()));
                    p.add(egui::Shape::line(pts, border));
                } else if hovered {
                    p.rect_filled(tr, top_round, theme::mix(th.surface(), th.foreground, 0.06));
                }

                let color = if active { th.foreground } else { th.muted() };
                let text_x = tr.left() + PAD_X + ICON_W + GAP;
                let close_center = tr.right() - PAD_X - CLOSE_W * 0.5;
                let close_rect = Rect::from_center_size(
                    egui::pos2(close_center, tr.center().y),
                    vec2(CLOSE_W, CLOSE_W),
                );
                let text_max = (close_rect.left() - 6.0 - text_x).max(20.0);
                p.text(
                    egui::pos2(tr.left() + PAD_X, tr.center().y),
                    Align2::LEFT_CENTER,
                    // Mismo ❯ angosto que las tarjetas de la barra lateral.
                    "❯",
                    font.clone(),
                    if active { th.accent } else { th.muted() },
                );
                let title = crate::sidebar::truncate_right(&p, &titles[i], font.clone(), color, text_max);
                p.text(egui::pos2(text_x, tr.center().y), Align2::LEFT_CENTER, title, font.clone(), color);

                let cresp = ui.interact(close_rect, Id::new(("strip_close", id)), Sense::click());
                // La × siempre visible en la pestaña activa; en las demás, al pasar el mouse.
                if hovered || active {
                    widgets::paint_close(&p, close_rect, &th, cresp.hovered());
                } else if let Some(&mark) = finish_marks.get(&id) {
                    p.circle_filled(close_rect.center(), 3.5, crate::sidebar::finish_mark_color(&th, mark));
                }
                resp.context_menu(|ui| {
                    ui.set_min_width(170.0);
                    if ui.button("Renombrar pestaña").clicked() {
                        rename = Some(id);
                        ui.close();
                    }
                    if ui.button("Sacar del workspace").clicked() {
                        ungroup = Some(id);
                        ui.close();
                    }
                    if ui.button("Cerrar pestaña").clicked() {
                        close = Some(id);
                        ui.close();
                    }
                });
                // Arrastrar no activa la pestaña ni pulsa la ×: sólo un clic sin
                // desplazamiento abre/activa o cierra.
                let close_clicked = !strip_dragging && !dragging && (cresp.clicked() || resp.middle_clicked());
                if close_clicked {
                    close = Some(id);
                } else if resp.clicked() && !strip_dragging && !dragging {
                    clicked = Some(id);
                }
                if resp.double_clicked() && !strip_dragging && !dragging {
                    rename = Some(id);
                }
                if dragging {
                    // Veladura tenue sobre la pestaña arrastrada; el contenido
                    // queda en su sitio pero se lee el gesto de reordenar.
                    p.rect_filled(tr, top_round, strip_bg.gamma_multiply(0.25));
                }
            }
            if strip_dragging && let Some(_dragged_id) = drag_from {
                let to = strip_drop_index(&rects, pointer);
                let top = rects.first().map(|r| r.top()).unwrap_or(strip.top() + TOP_GAP);
                let bottom = rects.first().map(|r| r.bottom()).unwrap_or(strip.bottom());
                let edge = match rects.get(to) {
                    Some(r) => r.left(),
                    None => rects.last().map(|r| r.right()).unwrap_or(content.right()),
                };
                let marker = Rect::from_min_max(egui::pos2(edge - 1.0, top), egui::pos2(edge + 1.0, bottom));
                p.rect_filled(marker, 0.0, th.accent);
            }
            if active_changed && let Some(rect) = active_rect {
                ui.scroll_to_rect(rect, None);
            }
            active_rect
        });

    let p = ui.painter();
    // Línea base a todo el ancho, salvo bajo la pestaña activa (se funde con
    // el contenido).
    let border_y = strip.bottom() - 0.5;
    let visible_active = scroll.inner.map(|a| {
        (a.left().clamp(viewport.left(), viewport.right()), a.right().clamp(viewport.left(), viewport.right()))
    });
    match visible_active {
        Some((left, right)) => {
            p.hline(egui::Rangef::new(strip.left(), left), border_y, border);
            p.hline(egui::Rangef::new(right, strip.right()), border_y, border);
        }
        None => {
            p.hline(strip.x_range(), border_y, border);
        }
    }

    if overflows {
        let offset = scroll.state.offset().x;
        let max_offset = (scroll.content_size.x - scroll.inner_rect.width()).max(0.0);
        let band_y = egui::Rangef::new(strip.top() + TOP_GAP, strip.bottom() - 1.0);
        if offset > 0.5 {
            let band = Rect::from_x_y_ranges(egui::Rangef::new(viewport.left(), viewport.left() + FADE_W), band_y);
            paint_edge_fade(p, band, strip_bg, FadeSide::Left);
        }
        if offset < max_offset - 0.5 {
            let band = Rect::from_x_y_ranges(egui::Rangef::new(viewport.right() - FADE_W, viewport.right()), band_y);
            paint_edge_fade(p, band, strip_bg, FadeSide::Right);
        }
    }

    let plus_rect = Rect::from_center_size(
        egui::pos2(
            viewport.right() + 4.0 + (PLUS_W - 4.0) * 0.5,
            strip.top() + TOP_GAP + (HEIGHT - TOP_GAP - 1.0) * 0.5,
        ),
        vec2(PLUS_W - 4.0, PLUS_W - 4.0),
    );
    let presp = ui.interact(plus_rect, Id::new("strip_plus"), Sense::click());
    if presp.hovered() {
        ui.painter().rect_filled(plus_rect, crate::icons::BTN_RADIUS, th.surface2());
    }
    icons::plus(
        ui.painter(),
        plus_rect,
        if presp.hovered() { th.foreground } else { th.muted() },
    );
    let presp = presp.tip("Nueva pestaña en el workspace");
    if presp.clicked() {
        plus = true;
    }

    // Aplicar fuera del bucle (la fila se reconstruye en el próximo cuadro).
    if let Some(id) = clicked {
        app.activate_tab_id(id);
    }
    if let Some(id) = rename {
        if let Some(i) = app.tab_index(id) {
            let text = app.tab_title(&app.tabs[i]);
            app.overlay = crate::app::Overlay::RenameTab { index: i, text };
        }
    }
    if let Some(id) = ungroup {
        app.remove_from_workspace(id);
    }
    if let Some((id, insert_at)) = pending_move {
        let moved = workspaces::move_in_workspace(&app.workspaces, wi, id, insert_at);
        if moved != app.workspaces {
            app.workspaces = moved;
            app.mark_dirty();
        }
    }
    if let Some(id) = close {
        if let Some(i) = app.tab_index(id) {
            app.close_tab(i, &ctx);
        }
    }
    if plus {
        app.new_tab_in(&ctx, None, Some(wi));
    }
}

/// Índice de inserción (0..=n) comparando la x del puntero con el centro de
/// cada pestaña. Sin puntero inserta al final.
fn strip_drop_index(rects: &[Rect], pointer: Option<egui::Pos2>) -> usize {
    let Some(p) = pointer else { return rects.len() };
    for (i, r) in rects.iter().enumerate() {
        if p.x < r.center().x {
            return i;
        }
    }
    rects.len()
}

fn paint_edge_fade(painter: &egui::Painter, band: Rect, color: Color32, side: FadeSide) {
    let (left, right) = match side {
        FadeSide::Left => (color, Color32::TRANSPARENT),
        FadeSide::Right => (Color32::TRANSPARENT, color),
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(band.left_top(), left);
    mesh.colored_vertex(band.right_top(), right);
    mesh.colored_vertex(band.right_bottom(), right);
    mesh.colored_vertex(band.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

fn fit_widths(natural: &[f32], budget: f32) -> Vec<f32> {
    if natural.iter().sum::<f32>() <= budget {
        return natural.to_vec();
    }
    let mut sorted = natural.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut remaining = budget;
    let mut cap = MIN_W;
    for (i, &w) in sorted.iter().enumerate() {
        let even_share = remaining / (sorted.len() - i) as f32;
        if w > even_share {
            cap = even_share;
            break;
        }
        remaining -= w;
    }
    let cap = cap.max(MIN_W);
    natural.iter().map(|&w| w.min(cap).max(MIN_W)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_drop_index_usa_los_centros_de_las_pestanas() {
        let rects = [
            Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(20.0, 30.0)),
            Rect::from_min_size(egui::pos2(20.0, 0.0), vec2(20.0, 30.0)),
            Rect::from_min_size(egui::pos2(40.0, 0.0), vec2(20.0, 30.0)),
        ];
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(0.0, 10.0))), 0);
        // El borde izquierdo de una pestaña sigue cayendo antes que ella.
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(20.0, 10.0))), 1);
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(25.0, 10.0))), 1);
        // Pasado el centro de la última, insertar al final.
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(49.0, 10.0))), 2);
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(50.0, 10.0))), 3);
        assert_eq!(strip_drop_index(&rects, Some(egui::pos2(100.0, 10.0))), 3);
        assert_eq!(strip_drop_index(&rects, None), 3);
        assert_eq!(strip_drop_index(&[], Some(egui::pos2(1.0, 1.0))), 0);
    }

    fn total(widths: &[f32]) -> f32 {
        widths.iter().sum()
    }

    #[test]
    fn keeps_natural_widths_when_they_fit() {
        assert_eq!(fit_widths(&[150.0, 200.0], 400.0), vec![150.0, 200.0]);
    }

    #[test]
    fn shrinks_widest_tabs_first_to_fill_budget() {
        let widths = fit_widths(&[120.0, 240.0, 240.0], 480.0);
        assert_eq!(widths, vec![120.0, 180.0, 180.0]);
    }

    #[test]
    fn never_shrinks_below_min_width_so_strip_overflows() {
        let widths = fit_widths(&[200.0; 10], 600.0);
        assert!(widths.iter().all(|&w| w == MIN_W));
        assert!(total(&widths) > 600.0);
    }

    #[test]
    fn fills_budget_exactly_when_shrinking_is_enough() {
        let widths = fit_widths(&[240.0, 115.0], 300.0);
        assert!((total(&widths) - 300.0).abs() < 0.01);
        assert!(widths.iter().all(|&w| w >= MIN_W));
    }
}
