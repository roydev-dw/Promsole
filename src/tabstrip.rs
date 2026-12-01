//! Fila de pestañas de un workspace, estilo tabline de Neovim: arriba del
//! área principal (a la derecha de la barra lateral), bajo la barra de título.
//! Se muestra siempre que la pestaña activa pertenece a un workspace (aunque
//! tenga una sola pestaña). Pestañas tipo "carpeta": la activa se funde con el
//! contenido y la línea base corre a todo el ancho salvo bajo ella.

use crate::widgets::TipExt;
use egui::{Align2, Id, Rect, Sense, Stroke, vec2};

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
    let budget = (strip.width() - PLUS_W - 16.0).max(0.0);
    let sum: f32 = widths.iter().sum();
    if sum > budget && sum > 0.0 {
        let factor = budget / sum;
        for w in &mut widths {
            *w = (*w * factor).max(MIN_W);
        }
    }

    let mut rects = Vec::with_capacity(ids.len());
    let mut x = strip.left() + 8.0;
    for &w in &widths {
        rects.push(Rect::from_min_max(
            egui::pos2(x, strip.top() + TOP_GAP),
            egui::pos2(x + w, strip.bottom()),
        ));
        x += w;
    }
    let active_pos = ids.iter().position(|&id| Some(id) == active_id);
    let active_rect = active_pos.map(|i| rects[i]);

    let p = ui.painter();
    p.rect_filled(strip, 0.0, theme::mix(th.surface(), th.background, 0.35));
    // Línea base a todo el ancho, salvo bajo la pestaña activa (se funde con
    // el contenido).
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

    let top_round = egui::CornerRadius { nw: RADIUS as u8, ne: RADIUS as u8, sw: 0, se: 0 };
    for (i, (&id, &tr)) in ids.iter().zip(rects.iter()).enumerate() {
        let resp = ui.interact(tr, Id::new(("strip_tab", id)), Sense::click());
        let hovered = ui.rect_contains_pointer(tr);
        let active = Some(id) == active_id;
        if active {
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
        } else if let Some(&mark) = app.finish_marks.get(&id) {
            p.circle_filled(close_rect.center(), 3.5, crate::sidebar::finish_mark_color(&th, mark));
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

    let plus_rect = Rect::from_center_size(
        egui::pos2(x + 4.0 + (PLUS_W - 4.0) * 0.5, strip.top() + TOP_GAP + (HEIGHT - TOP_GAP - 1.0) * 0.5),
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
