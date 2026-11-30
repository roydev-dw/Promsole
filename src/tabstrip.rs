//! Fila de pestañas de un workspace, estilo tabline de Neovim: arriba del
//! área principal (a la derecha de la barra lateral), bajo la barra de título.
//! Sólo se muestra cuando la pestaña activa pertenece a un workspace.

use egui::{Align2, Id, Rect, Sense, Stroke, vec2};

use crate::app::App;
use crate::icons;
use crate::theme;
use crate::widgets;
use crate::workspaces;

/// Alto de la fila: ~1.8 celdas de terminal.
pub const HEIGHT: f32 = 30.0;
const PLUS_W: f32 = 30.0;
const PAD_X: f32 = 12.0;
const GAP: f32 = 8.0;
const ICON_W: f32 = 16.0;
const CLOSE_W: f32 = 16.0;
const MIN_W: f32 = 110.0;
const MAX_W: f32 = 240.0;

/// Dibuja la fila en `strip` y atiende clics, clic medio, ×, menú contextual
/// y el botón +. El rectángulo lo reserva quien arma el layout principal.
pub fn tabstrip(app: &mut App, ui: &mut egui::Ui, strip: Rect) {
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
    let mut plus = false;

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
    let mut widths: Vec<f32> = titles
        .iter()
        .map(|title| {
            let tw = ui.painter().layout_no_wrap(title.clone(), font.clone(), th.foreground).size().x;
            (tw + fixed).clamp(MIN_W, MAX_W)
        })
        .collect();
    // Si no caben todas, se reparten el espacio disponible sin bajar de MIN_W.
    let budget = (strip.width() - PLUS_W - 8.0).max(0.0);
    let sum: f32 = widths.iter().sum();
    if sum > budget && sum > 0.0 {
        let factor = budget / sum;
        for w in &mut widths {
            *w = (*w * factor).max(MIN_W);
        }
    }

    let mut rects = Vec::with_capacity(ids.len());
    let mut x = strip.left();
    for &w in &widths {
        rects.push(Rect::from_min_size(
            egui::pos2(x, strip.top() + 2.0),
            vec2(w, HEIGHT - 4.0),
        ));
        x += w;
    }
    let active_pos = ids.iter().position(|&id| Some(id) == active_id);
    let active_rect = active_pos.map(|i| rects[i]);

    let p = ui.painter();
    p.rect_filled(strip, 0.0, theme::mix(th.surface(), th.background, 0.35));
    // El borde inferior se interrumpe bajo la pestaña activa: allí lo
    // reemplaza la línea de acento (no se dibuja dos veces).
    let border = Stroke::new(1.0, th.border());
    let border_y = strip.bottom() - 0.5;
    match active_rect {
        Some(a) => {
            p.hline(egui::Rangef::new(strip.left(), a.left()), border_y, border);
            p.hline(egui::Rangef::new(a.right(), strip.right()), border_y, border);
        }
        None => {
            p.hline(strip.x_range(), border_y, border);
        }
    }

    for (i, (&id, tr)) in ids.iter().zip(rects.iter()).enumerate() {
        let resp = ui.interact(*tr, Id::new(("strip_tab", id)), Sense::click());
        let hovered = ui.rect_contains_pointer(*tr);
        let active = Some(id) == active_id;
        let fill = if active {
            theme::mix(th.surface(), th.foreground, 0.12)
        } else if hovered {
            theme::mix(th.surface(), th.foreground, 0.06)
        } else {
            theme::mix(th.surface(), th.background, 0.20)
        };
        p.rect_filled(*tr, 0.0, fill);
        if active {
            p.hline(
                egui::Rangef::new(tr.left(), tr.right()),
                strip.bottom() - 0.5,
                Stroke::new(2.0, th.accent),
            );
        } else if i + 1 < ids.len() {
            p.vline(
                tr.right(),
                egui::Rangef::new(tr.top() + 6.0, tr.bottom() - 6.0),
                border,
            );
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
            ">_",
            font.clone(),
            if active { th.accent } else { th.muted() },
        );
        let title = crate::sidebar::truncate_right(ui.painter(), &titles[i], font.clone(), color, text_max);
        p.text(egui::pos2(text_x, tr.center().y), Align2::LEFT_CENTER, title, font.clone(), color);

        let cresp = ui.interact(close_rect, Id::new(("strip_close", id)), Sense::click());
        // La × siempre visible en la pestaña activa; en las demás, al pasar el mouse.
        if hovered || active {
            widgets::paint_close(ui.painter(), close_rect, &th, cresp.hovered());
        }
        resp.context_menu(|ui| {
            ui.set_min_width(170.0);
            if ui.button("Sacar del workspace").clicked() {
                ungroup = Some(id);
                ui.close();
            }
            if ui.button("Cerrar pestaña").clicked() {
                close = Some(id);
                ui.close();
            }
        });
        if cresp.clicked() || resp.middle_clicked() {
            close = Some(id);
        } else if resp.clicked() {
            clicked = Some(id);
        }
    }

    let plus_rect = Rect::from_min_size(
        egui::pos2(strip.left() + x + 4.0, strip.top() + 3.0),
        vec2(PLUS_W - 8.0, HEIGHT - 8.0),
    );
    let presp = ui.interact(plus_rect, Id::new("strip_plus"), Sense::click());
    if presp.hovered() {
        ui.painter().rect_filled(plus_rect, 4.0, th.surface2());
    }
    icons::plus(
        ui.painter(),
        plus_rect,
        if presp.hovered() { th.foreground } else { th.muted() },
    );
    let presp = presp.on_hover_text("Nueva pestaña en el workspace");
    if presp.clicked() {
        plus = true;
    }

    // Aplicar fuera del bucle (la fila se reconstruye en el próximo cuadro).
    if let Some(id) = clicked {
        app.activate_tab_id(id);
    }
    if let Some(id) = ungroup {
        app.remove_from_workspace(id);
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
