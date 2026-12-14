//! Barra lateral de pestañas vertical: buscador, lista de
//! sesiones con ruta/rama, menú contextual y las mismas acciones de siempre.

use crate::widgets::TipExt;
use std::path::Path;

use egui::{Align2, Color32, FontId, Id, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, App, Overlay, short_path};
use crate::icons;
use crate::model::{SidebarSide, TAB_COLORS, Tab};
use crate::theme::{self, Theme};
use crate::widgets;
use crate::services::StatusLine;
use crate::workspaces::{self, Item};

/// Alto de referencia de una tarjeta (los tests de arrastre y la fila de
/// Configuración lo usan; las pestañas miden su alto según el contenido).
const ROW_H: f32 = 66.0;
const BTN: f32 = icons::BTN;
/// Radio, padding y separación de las tarjetas («2c Cards con preview»).
const CARD_RADIUS: f32 = 6.0;
const CARD_PAD: f32 = 11.0;
const CARD_GAP: f32 = 9.0;
/// Aire entre las filas de texto dentro de la tarjeta.
const LINE_GAP: f32 = 3.0;
/// Aire antes de la caja del comando y de la barra de progreso.
const BLOCK_GAP: f32 = 8.0;
const CMD_PAD: f32 = 7.0;
const CMD_RADIUS: f32 = 4.0;
const PROGRESS_H: f32 = 2.0;
/// Aire horizontal dentro del botón «Levantar».
const BTN_PAD_X: f32 = 8.0;
const STATE_DOT_R: f32 = 3.0;

/// Sangría del texto respecto del borde interior de la tarjeta (columna del título).
const TITLE_INDENT: f32 = 22.0;
/// Ancho del ícono de rama con su aire, y separación entre elementos de la fila de ruta.
const BRANCH_ICON_W: f32 = 16.0;
const PATH_GAP: f32 = 8.0;
/// Desplazamiento del campo de búsqueda: su lupa cae sobre el icono de sesión de las
/// tarjetas (CARD_PAD + 7 de centro del ícono - 3 de centro de la lupa) y el
/// placeholder (SEARCH_TEXT_X = 18) sobre la columna de los títulos.
const SEARCH_INDENT: f32 = CARD_PAD + 4.0;

/// Texto de la caja de estado cuando Claude espera al usuario.
const NEEDS_TEXT: &str = "Claude te necesita";

/// Escala de fuente de ruta y comando respecto del título.
const PATH_SCALE: f32 = 0.9;

/// Texto «N aviso(s)» del indicador derecho.
fn warnings_label(n: usize) -> String {
    if n == 1 { "1 aviso".to_string() } else { format!("{n} avisos") }
}

/// Cuántos avisos (`Segment::Warning`) hay en los segmentos.
fn count_warnings(segs: &[crate::structured::Segment]) -> usize {
    segs.iter().filter(|s| matches!(s, crate::structured::Segment::Warning { .. })).count()
}

/// Avisos del bloque: usa la caché de segmentos si el panel ya lo dibujó; si no
/// parsea la salida y memoriza el resultado (sólo se recalcula si cambia).
fn block_warnings(ctx: &egui::Context, pane: crate::model::PaneId, index: usize, block: &crate::model::Block) -> usize {
    if let Some(c) = &block.cache {
        return count_warnings(&c.segments);
    }
    if block.output.is_empty() {
        return 0;
    }
    let key = Id::new(("sidebar_warns", pane, index, block.output.version));
    if let Some(n) = ctx.data(|d| d.get_temp::<usize>(key)) {
        return n;
    }
    let n = parse_warnings(&block.output);
    ctx.data_mut(|d| d.insert_temp(key, n));
    n
}

fn parse_warnings(output: &crate::term::OutputBuffer) -> usize {
    let text = output.plain_text();
    let lines: Vec<&str> = text.lines().collect();
    count_warnings(&crate::structured::parse(&lines))
}

/// Indicador derecho de la primera fila, por orden de prioridad.
#[derive(Clone, Debug, PartialEq)]
enum Indicator {
    /// Claude espera al usuario (progreso en pausa): manda sobre todo lo demás.
    NeedsYou,
    Warnings(usize),
    Failed(i32),
    ActiveDot,
    RunningDot,
    FinishDot(crate::notify::FinishMark),
    None,
}

fn pick_indicator(
    needs: bool,
    warnings: usize,
    failed: Option<i32>,
    active: bool,
    running: bool,
    finish: Option<crate::notify::FinishMark>,
) -> Indicator {
    if needs {
        Indicator::NeedsYou
    } else if warnings > 0 {
        Indicator::Warnings(warnings)
    } else if let Some(code) = failed {
        Indicator::Failed(code)
    } else if active {
        Indicator::ActiveDot
    } else if running {
        Indicator::RunningDot
    } else if let Some(m) = finish {
        Indicator::FinishDot(m)
    } else {
        Indicator::None
    }
}

/// Progreso a mostrar en la barra de la tarjeta.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Bar {
    /// Porcentaje 0..=100 y color según el estado.
    Percent(u8, crate::term::Progress),
    Indeterminate,
}

/// Tiempo sin salida tras el cual un comando sin progreso informado deja de
/// verse «trabajando» (un servidor quieto, o Claude esperando tu mensaje).
const ACTIVITY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

/// `None` si no hay comando en curso. El progreso informado (OSC 9;4) manda;
/// sin él, barra indeterminada solo mientras el comando saca salida.
fn bar_for(running: bool, progress: Option<crate::term::Progress>, active: bool) -> Option<Bar> {
    if !running {
        return None;
    }
    match progress {
        Some(p) => Some(match p.percent() {
            Some(pc) => Bar::Percent(pc, p),
            None => Bar::Indeterminate,
        }),
        None => active.then_some(Bar::Indeterminate),
    }
}

/// Rango (x0, x1) del segmento deslizante de la barra indeterminada: mide el
/// 30 % del ancho y recorre de un borde al otro, recortado a la pista.
fn indeterminate_span(width: f32, time: f64) -> (f32, f32) {
    let seg = width * 0.3;
    let phase = ((time / 1.4).fract()) as f32;
    let start = -seg + phase * (width + seg);
    (start.max(0.0), (start + seg).min(width))
}

fn paint_bar(p: &egui::Painter, th: &Theme, track_bg: Color32, rect: Rect, bar: Bar, time: f64) {
    let r = rect.height() * 0.5;
    p.rect_filled(rect, r, theme::mix(track_bg, th.foreground, 0.18));
    let (x0, x1, color) = match bar {
        Bar::Percent(pc, kind) => {
            let color = match kind {
                crate::term::Progress::Error(_) => th.error(),
                crate::term::Progress::Paused(_) => th.warning(),
                _ => th.accent,
            };
            (0.0, rect.width() * pc as f32 / 100.0, color)
        }
        Bar::Indeterminate => {
            let (a, b) = indeterminate_span(rect.width(), time);
            (a, b, th.accent)
        }
    };
    if x1 - x0 >= 0.5 {
        let fill = Rect::from_min_max(pos2(rect.left() + x0, rect.top()), pos2(rect.left() + x1, rect.bottom()));
        p.rect_filled(fill, r, color);
    }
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

/// Línea de servidor de la tarjeta: puerto ocupado (error) o enlace local.
#[derive(Clone, Debug, PartialEq)]
enum Info {
    Busy(String),
    Link(crate::services::ServerUrl),
}

/// El puerto ocupado manda sobre la URL (si hay URL, ya se limpió el aviso).
fn pick_info(busy: Option<Option<u16>>, url: Option<crate::services::ServerUrl>) -> Option<Info> {
    match (busy, url) {
        (Some(port), _) => Some(Info::Busy(crate::services::busy_label(port))),
        (None, Some(u)) => Some(Info::Link(u)),
        (None, None) => None,
    }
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
    /// Último comando ejecutado (el en curso, o el del último bloque).
    last_cmd: Option<String>,
    /// Avisos del último bloque terminado.
    warnings: usize,
    /// Código de salida del último bloque si falló.
    failed: Option<i32>,
    bar: Option<Bar>,
    /// Claude espera al usuario en alguna pestaña del item.
    needs: bool,
    /// Resumen de servicios (sólo workspaces); `true` = color de error.
    services: Vec<(String, bool)>,
    /// Primera pestaña con fallo y los nombres de todas las que fallaron.
    failed_first: Option<u64>,
    failed_names: Vec<String>,
    /// Cuántas pestañas arrancaría «Levantar todo» y cuántas detendría «Detener todo».
    start_n: usize,
    stop_m: usize,
    /// Nombres de las pestañas que arrancaría el botón «Levantar».
    start_names: Vec<String>,
    info: Option<Info>,
}

/// Convierte los items puros en filas con la información que pinta la tarjeta.
fn build_rows(app: &App, ctx: &egui::Context, items: Vec<Item>, filter: &str) -> Vec<(usize, Row)> {
    // Depuración: `--fake-card-warnings N` pinta avisos falsos en la PRIMERA
    // tarjeta de pestaña (una sola vez, aunque haya varias filas visibles).
    let faked = std::cell::Cell::new(false);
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
            let pane = app.panes.get(&tab.focused);
            let last_cmd = pane
                .and_then(|p| {
                    p.running
                        .as_ref()
                        .map(|b| b.command.clone())
                        .or_else(|| p.blocks.last().map(|b| b.command.clone()))
                })
                .map(|c| c.lines().next().unwrap_or_default().trim().to_string())
                .filter(|c| !c.is_empty());
            let last_block = pane.and_then(|p| p.blocks.len().checked_sub(1).map(|i| (i, &p.blocks[i])));
            let mut warnings = match (pane, last_block) {
                (Some(p), Some((i, b))) => block_warnings(ctx, p.id, i, b),
                _ => 0,
            };
            // Avisos falsos: sólo en la primera tarjeta de pestaña (no en workspaces).
            if app.debug_fake_card_warnings > 0 && item.workspace.is_none() && !faked.get() {
                warnings = app.debug_fake_card_warnings;
                faked.set(true);
            }
            let failed = last_block.and_then(|(_, b)| b.failed().then(|| b.exit_code.unwrap_or(1)));
            let needs = item.tab_ids.iter().filter_map(|id| app.tabs.iter().find(|t| t.id == *id)).any(|t| app.tab_needs_you(t));
            // Pausa = «te necesita»: barra ámbar fija, sin animación.
            let bar = if needs {
                Some(Bar::Percent(100, crate::term::Progress::Paused(100)))
            } else {
                pane.and_then(|p| {
                    let b = p.running.as_ref();
                    let active = b.and_then(|b| b.last_output).is_some_and(|t| t.elapsed() < ACTIVITY_WINDOW);
                    bar_for(p.is_running(), b.and_then(|b| b.progress), active)
                })
            };
            let states = item.workspace.map(|wi| app.workspace_tab_states(wi)).unwrap_or_default();
            let services = crate::services::summary_of(&states);
            let failed_ids: Vec<u64> = states.iter().filter(|(_, s)| s.failed).map(|(id, _)| *id).collect();
            let failed_names: Vec<String> = failed_ids
                .iter()
                .filter_map(|id| app.tabs.iter().find(|t| t.id == *id))
                .map(|t| app.tab_title(t))
                .collect();
            let start_names: Vec<String> = crate::services::tabs_to_start(&states)
                .iter()
                .filter_map(|id| app.tabs.iter().find(|t| t.id == *id))
                .map(|t| app.tab_title(t))
                .collect();
            let (start_n, stop_m) = (start_names.len(), crate::services::tabs_to_stop(&states).len());
            let info = pane.and_then(|p| pick_info(p.server.busy, p.server.url.clone()));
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
                    last_cmd,
                    warnings,
                    failed,
                    bar,
                    needs,
                    services,
                    failed_first: failed_ids.first().copied(),
                    failed_names,
                    start_n,
                    stop_m,
                    start_names,
                    info,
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
        ui.painter().text(
            pos2(rect.left() + 16.0, rect.center().y),
            Align2::CENTER_CENTER,
            ">_",
            FontId::monospace(11.0),
            th.foreground,
        );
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

/// Título de la fila: el explícito de la pestaña o, si no hay, la carpeta actual.
pub(crate) fn row_title(app: &App, tab: &Tab, _path: &str, cwd: &str) -> String {
    if let Some(t) = &tab.custom_title {
        return t.clone();
    }
    let app_title = app.tab_title(tab);
    let dir = Path::new(cwd);
    if dirs::home_dir().as_deref() == Some(dir) {
        return "Nueva sesión".to_string();
    }
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(app_title)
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
    // Inactiva: igual al panel. Activa: elevada (panel + 5 % del primer plano).
    let base = if active {
        theme::mix(th.surface(), th.foreground, 0.05)
    } else if hovered {
        theme::mix(th.surface(), th.foreground, 0.03)
    } else {
        th.surface()
    };
    match color {
        Some(c) => {
            // Pastel: el color de la pestaña aclarado hacia el blanco y aplicado
            // muy diluido sobre la base, para un tinte apenas perceptible.
            let pastel = tab_pastel(th, c);
            let t = if active { 0.12 } else if hovered { 0.10 } else { 0.08 };
            (
                theme::mix(base, pastel, t),
                theme::mix(th.surface(), pastel, if active { 0.42 } else { 0.32 }),
                1.0,
            )
        }
        None => (
            base,
            if active { theme::mix(th.border(), th.foreground, 0.25) } else { th.border() },
            1.0,
        ),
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

struct CardFonts {
    title: FontId,
    path: FontId,
    cmd: FontId,
    title_h: f32,
    path_h: f32,
    cmd_h: f32,
    plan: PathPlan,
}

/// Cómo se reparte la fila de ruta: qué versión de la ruta se muestra y si la
/// rama va en la misma fila o en una línea propia.
#[derive(Clone, Debug, PartialEq)]
struct PathPlan {
    path: String,
    branch_inline: bool,
    branch_line: bool,
}

/// `~/a/b/c` -> `~/…/c`; `/a/b/c` -> `/…/c`. `None` si no hay carpetas intermedias.
fn abbreviate_path(path: &str) -> Option<String> {
    let (root, rest) = match path.strip_prefix('~') {
        Some(r) => ("~", r),
        None => ("", path),
    };
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    Some(format!("{root}/…/{}", parts[parts.len() - 1]))
}

/// Último componente completo de la ruta.
fn last_component(path: &str) -> String {
    path.split('/').rev().find(|s| !s.is_empty()).unwrap_or(path).to_string()
}

/// Decide la distribución de la fila de ruta sin cortar nombres a media
/// palabra: ruta completa, luego abreviada, luego solo el último componente.
/// Si la rama no cabe junto a la ruta, pasa a su propia línea.
fn plan_path_row(measure: &dyn Fn(&str) -> f32, path: &str, branch_w: Option<f32>, changes_w: f32, avail: f32) -> PathPlan {
    let mut candidates = vec![path.to_string()];
    if let Some(a) = abbreviate_path(path) {
        candidates.push(a);
    }
    let last = last_component(path);
    if !candidates.contains(&last) {
        candidates.push(last.clone());
    }
    let changes_slot = if changes_w > 0.0 { changes_w + PATH_GAP } else { 0.0 };
    match branch_w {
        Some(bw) => {
            if let Some(c) = candidates.iter().find(|c| measure(c) + PATH_GAP + bw + changes_slot <= avail) {
                return PathPlan { path: c.clone(), branch_inline: true, branch_line: false };
            }
            let c = candidates.iter().find(|c| measure(c) <= avail).cloned().unwrap_or(last);
            PathPlan { path: c, branch_inline: false, branch_line: true }
        }
        None => {
            let c = candidates.iter().find(|c| measure(c) + changes_slot <= avail).cloned().unwrap_or(last);
            PathPlan { path: c, branch_inline: false, branch_line: false }
        }
    }
}

/// Ícono de rama seguido del nombre, empezando en `x`.
fn paint_branch(p: &egui::Painter, font: FontId, color: Color32, text: &str, x: f32, y: f32) {
    icons::branch(p, Rect::from_center_size(pos2(x + 7.0, y), vec2(14.0, 14.0)), color);
    p.text(pos2(x + BRANCH_ICON_W, y), Align2::LEFT_CENTER, text, font, color);
}

/// Alto de la tarjeta según su contenido: título + ruta (más la rama si va en
/// su propia línea), la caja de estado (último comando, resumen o «te
/// necesita»), la línea de servidor, el botón «Levantar» (workspaces con algo
/// que levantar) y la barra de progreso (sólo en curso).
fn card_height(title_h: f32, path_h: f32, branch_line: bool, cmd_h: Option<f32>, info: bool, start_btn: bool, bar: bool) -> f32 {
    2.0 * CARD_PAD
        + title_h
        + LINE_GAP
        + path_h
        + if branch_line { LINE_GAP + path_h } else { 0.0 }
        + cmd_h.map(|h| BLOCK_GAP + h + 2.0 * CMD_PAD).unwrap_or(0.0)
        + if info { info_gap(cmd_h.is_some()) + path_h } else { 0.0 }
        + if start_btn { BLOCK_GAP + start_btn_h(path_h) } else { 0.0 }
        + if bar { BLOCK_GAP + PROGRESS_H } else { 0.0 }
}

/// Alto del botón «Levantar»: la fila de texto más aire arriba y abajo.
fn start_btn_h(path_h: f32) -> f32 {
    path_h + 8.0
}

/// Aire antes de la línea de servidor: más si va bajo la caja de estado.
fn info_gap(after_box: bool) -> f32 {
    if after_box { BLOCK_GAP } else { LINE_GAP }
}

/// Zonas interactivas que `paint_card` deja al llamador.
struct CardHits {
    fill: Color32,
    close: Rect,
    /// Botón «Levantar N» (sólo workspaces con algo que levantar).
    start: Option<Rect>,
    /// Caja del resumen cuando hay fallos: un clic activa la primera pestaña fallida.
    status: Option<Rect>,
    /// Enlace `localhost:PUERTO`.
    link: Option<Rect>,
}

/// Pinta una tarjeta de pestaña/workspace y devuelve el fondo usado y las
/// zonas interactivas.
#[allow(clippy::too_many_arguments)]
fn paint_card(
    ui: &mut egui::Ui,
    th: &Theme,
    row: &Row,
    rect: Rect,
    active: bool,
    hovered: bool,
    in_center: bool,
    line: Option<StatusLine>,
    f: &CardFonts,
) -> CardHits {
    let p = ui.painter().clone();
    let (fill, edge, edge_w) = card_colors(th, row.color, active, hovered);
    p.rect_filled(rect, CARD_RADIUS, fill);
    p.rect_stroke(rect, CARD_RADIUS, Stroke::new(edge_w, edge), StrokeKind::Inside);
    if in_center {
        p.rect_stroke(rect.expand(1.0), CARD_RADIUS, Stroke::new(2.0, th.accent), StrokeKind::Inside);
    }
    let soft = theme::mix(fill, th.foreground, 0.72);
    let (l, r) = (rect.left() + CARD_PAD, rect.right() - CARD_PAD);
    let is_ws = row.workspace.is_some();
    let mut y = rect.top() + CARD_PAD;

    // ------------------------------------------------------------- fila 1
    let y1 = y + f.title_h * 0.5;
    let icon_c = if active { th.accent } else { soft };
    if is_ws {
        let icon_rect = Rect::from_center_size(pos2(l + 7.0, y1), vec2(icons::ICON_SIZE, icons::ICON_SIZE));
        icons::layers(&p, icon_rect, icon_c);
    } else {
        // Mismo ❯ celeste (acento) que el prompt de la línea de comandos.
        p.text(pos2(l + 7.0, y1), Align2::CENTER_CENTER, "❯", f.title.clone(), th.accent);
    }
    let text_x = l + TITLE_INDENT;

    // Indicador derecho (prioridad: avisos, falla, activa, en curso, fin).
    let ind = pick_indicator(row.needs, row.warnings, row.failed, active, row.running, row.finish_mark);
    let ind_label: Option<(String, Color32)> = match &ind {
        Indicator::Warnings(n) => Some((format!("▲ {}", warnings_label(*n)), th.warning())),
        Indicator::Failed(c) => Some((format!("salida {c}"), th.error())),
        _ => None,
    };
    // Los puntos de estado van en la columna de la ×, que los tapa al pasar el puntero.
    let close = widgets::close_rect_at(rect, y1);
    let dot_x = close.center().x;
    let cy = y1;
    let mut right_edge = if ind_label.is_some() {
        // La etiqueta de texto se alinea con su borde derecho a la izquierda de la ×.
        close.left() - 6.0
    } else {
        r
    };

    let ind_slot = match (&ind, &ind_label) {
        (_, Some((t, c))) => p.layout_no_wrap(t.clone(), f.path.clone(), *c).size().x,
        (Indicator::NeedsYou, _) => r - dot_x + 3.5,
        (Indicator::ActiveDot, _) => r - dot_x + STATE_DOT_R,
        (Indicator::RunningDot, _) => r - dot_x + 3.0,
        (Indicator::FinishDot(_), _) => r - dot_x + 3.5,
        _ => 0.0,
    };

    match &ind {
        Indicator::Warnings(_) | Indicator::Failed(_) => {
            if let Some((t, c)) = ind_label {
                p.text(pos2(right_edge, cy), Align2::RIGHT_CENTER, t, f.path.clone(), c);
                right_edge -= ind_slot + 8.0;
            }
        }
        Indicator::NeedsYou => {
            p.circle_filled(pos2(dot_x, cy), 3.5, th.warning());
            right_edge = r - (ind_slot + 8.0);
        }
        Indicator::ActiveDot => {
            p.circle_filled(pos2(dot_x, cy), STATE_DOT_R, th.success());
            right_edge = r - (ind_slot + 8.0);
        }
        Indicator::RunningDot => {
            p.circle_filled(pos2(dot_x, cy), 3.0, th.accent);
            right_edge = r - (ind_slot + 8.0);
        }
        Indicator::FinishDot(m) => {
            p.circle_filled(pos2(dot_x, cy), 3.5, finish_mark_color(th, *m));
            right_edge = r - (ind_slot + 8.0);
        }
        Indicator::None => {}
    }

    // Workspace: contador de pestañas a la izquierda del indicador.
    if is_ws {
        let badge = if row.tab_ids.len() == 1 { "1 pestaña".to_string() } else { format!("{} pestañas", row.tab_ids.len()) };
        let bw = p.layout_no_wrap(badge.clone(), f.path.clone(), th.muted()).size().x;
        p.text(pos2(right_edge, cy), Align2::RIGHT_CENTER, badge, f.path.clone(), th.muted());
        right_edge -= bw + 8.0;
    }
    let title_c = if active { th.foreground } else { soft };
    // El título nunca llega a la zona de la × ni del indicador.
    let title_edge = right_edge.min(close.left() - 4.0);
    let title = truncate_right(&p, &row.title, f.title.clone(), title_c, (title_edge - text_x).max(20.0));
    p.text(pos2(text_x, cy), Align2::LEFT_CENTER, title, f.title.clone(), title_c);

    // ------------------------------------------------------------- fila 2
    y += f.title_h + LINE_GAP;
    let y2 = y + f.path_h * 0.5;
    let has_changes = row.insertions > 0 || row.deletions > 0;
    let changes_w = git_changes_width(&p, f.path.clone(), row.insertions, row.deletions);
    let changes_slot = if has_changes { changes_w + PATH_GAP } else { 0.0 };
    let branch_color = theme::mix(th.muted(), th.foreground, 0.25);
    let changes_on_path_row = has_changes && !f.plan.branch_line;
    if changes_on_path_row {
        paint_git_changes(&p, f.path.clone(), th, row.insertions, row.deletions, r, y2);
    }
    if f.plan.branch_inline {
        let bw = p.layout_no_wrap(row.branch.clone(), f.path.clone(), branch_color).size().x + BRANCH_ICON_W;
        let right = r - changes_slot;
        paint_branch(&p, f.path.clone(), branch_color, &row.branch, right - bw, y2);
    }
    let path_max = (r - text_x - if changes_on_path_row { changes_slot } else { 0.0 }).max(20.0);
    let path = truncate_right(&p, &f.plan.path, f.path.clone(), th.muted(), path_max);
    p.text(pos2(text_x, y2), Align2::LEFT_CENTER, path, f.path.clone(), th.muted());
    y += f.path_h;

    // ------------------------------------------- fila 2b: rama en línea propia
    if f.plan.branch_line {
        y += LINE_GAP;
        let y_rama = y + f.path_h * 0.5;
        if has_changes {
            paint_git_changes(&p, f.path.clone(), th, row.insertions, row.deletions, r, y_rama);
        }
        let max = (r - text_x - changes_slot).max(20.0);
        let rama = truncate_right(&p, &row.branch, f.path.clone(), branch_color, max);
        icons::branch(&p, Rect::from_center_size(pos2(l + 7.0, y_rama), vec2(14.0, 14.0)), branch_color);
        p.text(pos2(text_x, y_rama), Align2::LEFT_CENTER, rama, f.path.clone(), branch_color);
        y += f.path_h;
    }

    // ------------------------------------------- fila 3a: caja de estado
    // Último comando, resumen de servicios del workspace o «te necesita».
    let mut status_rect = None;
    if let Some(kind) = line {
        y += BLOCK_GAP;
        let sunk = if th.dark { theme::mix(fill, th.background, 0.55) } else { theme::mix(fill, th.foreground, 0.07) };
        let bx = Rect::from_min_size(pos2(text_x, y), vec2(r - text_x, f.cmd_h + 2.0 * CMD_PAD));
        p.rect_filled(bx, CMD_RADIUS, sunk);
        let cy3 = bx.center().y;
        let inner = (bx.width() - 2.0 * CMD_PAD).max(20.0);
        let cc = theme::mix(sunk, th.foreground, 0.75);
        match kind {
            StatusLine::Needs => {
                let amber = th.warning();
                let t = truncate_right(&p, NEEDS_TEXT, f.cmd.clone(), amber, inner);
                p.text(pos2(bx.left() + CMD_PAD, cy3), Align2::LEFT_CENTER, t, f.cmd.clone(), amber);
            }
            StatusLine::Services => {
                let clip = p.with_clip_rect(bx.shrink2(vec2(CMD_PAD, 0.0)));
                let mut x = bx.left() + CMD_PAD;
                for (i, (text, bad)) in row.services.iter().enumerate() {
                    if i > 0 {
                        x += clip.text(pos2(x, cy3), Align2::LEFT_CENTER, " · ", f.cmd.clone(), th.faint()).width();
                    }
                    let color = if *bad { th.error() } else { cc };
                    x += clip.text(pos2(x, cy3), Align2::LEFT_CENTER, text, f.cmd.clone(), color).width();
                }
                if row.failed_first.is_some() {
                    status_rect = Some(bx);
                }
            }
            StatusLine::LastCommand => {
                if let Some(cmd) = &row.last_cmd {
                    let prompt = "❯ ";
                    let pw = p.layout_no_wrap(prompt.into(), f.cmd.clone(), th.faint()).size().x;
                    p.text(pos2(bx.left() + CMD_PAD, cy3), Align2::LEFT_CENTER, prompt, f.cmd.clone(), th.faint());
                    let t = truncate_right(&p, cmd, f.cmd.clone(), cc, (inner - pw).max(20.0));
                    p.text(pos2(bx.left() + CMD_PAD + pw, cy3), Align2::LEFT_CENTER, t, f.cmd.clone(), cc);
                }
            }
        }
        y = bx.bottom();
    }

    // ------------------------------------------- fila 3c: servidor / puerto
    let mut link_rect = None;
    if let Some(info) = &row.info {
        y += info_gap(line.is_some());
        let yi = y + f.path_h * 0.5;
        let max = (r - text_x).max(20.0);
        match info {
            Info::Busy(text) => {
                let t = truncate_right(&p, text, f.path.clone(), th.error(), max);
                p.text(pos2(text_x, yi), Align2::LEFT_CENTER, t, f.path.clone(), th.error());
            }
            Info::Link(u) => {
                let t = truncate_right(&p, &u.label(), f.path.clone(), th.accent, max);
                let rc = p.text(pos2(text_x, yi), Align2::LEFT_CENTER, t, f.path.clone(), th.accent);
                if ui.rect_contains_pointer(rc) {
                    p.hline(rc.x_range(), rc.bottom() - 1.0, Stroke::new(1.0, th.accent));
                }
                link_rect = Some(rc);
            }
        }
        y += f.path_h;
    }

    // ------------------------------------- fila 3d: botón «Levantar N»
    let mut start_rect = None;
    if is_ws && row.start_n > 0 {
        y += BLOCK_GAP;
        let label = format!("Levantar {}", row.start_n);
        let font = f.path.clone();
        let tw = p.layout_no_wrap(label.clone(), font.clone(), th.foreground).size().x;
        let h = start_btn_h(f.path_h);
        let w = (BTN_PAD_X + 14.0 + 4.0 + tw + BTN_PAD_X).min(r - text_x);
        let br = Rect::from_min_size(pos2(text_x, y), vec2(w, h));
        let over = ui.rect_contains_pointer(br);
        let bg = if over { theme::mix(fill, th.foreground, 0.12) } else { Color32::TRANSPARENT };
        p.rect_filled(br, CMD_RADIUS, bg);
        p.rect_stroke(br, CMD_RADIUS, Stroke::new(1.0, if over { th.muted() } else { th.border() }), StrokeKind::Inside);
        let color = if over { th.foreground } else { soft };
        icons::play(&p, Rect::from_center_size(pos2(br.left() + BTN_PAD_X + 7.0, br.center().y), vec2(14.0, 14.0)), color);
        p.with_clip_rect(br).text(pos2(br.left() + BTN_PAD_X + 18.0, br.center().y), Align2::LEFT_CENTER, label, font, color);
        start_rect = Some(br);
        y = br.bottom();
    }

    // --------------------------------------------- fila 3b: barra de progreso
    if let Some(bar) = row.bar {
        y += BLOCK_GAP;
        let time = ui.ctx().input(|i| i.time);
        paint_bar(&p, th, fill, Rect::from_min_size(pos2(text_x, y), vec2(r - text_x, PROGRESS_H)), bar, time);
        if bar == Bar::Indeterminate {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    CardHits { fill, close, start: start_rect, status: status_rect, link: link_rect }
}

/// Panel lateral (izquierdo o derecho según `Settings::sidebar_side`). Llamar desde `App::ui` cuando `sidebar_visible` es true.
pub fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let th = app.theme.clone();
    let drag_from = app.tab_drag;
    let filter = app.tab_filter.trim().to_lowercase();

    let ids: Vec<u64> = app.tabs.iter().map(|t| t.id).collect();
    let items = workspaces::sidebar_items(&ids, &app.workspaces);
    let rows = build_rows(app, &ctx, items, &filter);
    let active_id = app.tabs.get(app.active).map(|t| t.id);
    let pointer = ui.input(|i| i.pointer.hover_pos());

    let panel = match app.settings.sidebar_side {
        SidebarSide::Left => egui::Panel::left("sidebar"),
        SidebarSide::Right => egui::Panel::right("sidebar"),
    };
    panel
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
                    pos2(hdr.left() + SEARCH_INDENT, hdr.bottom() - widgets::SEARCH_H),
                    pos2((split.left() - gap).max(hdr.left() + SEARCH_INDENT + 44.0), hdr.bottom()),
                );
                widgets::search_field_bare(ui, app, Id::new("tab_filter"), &mut tab_filter, "Buscar pestañas…", field);
                // Divisor de 1 px del ancho de las tarjetas, en la línea base del encabezado.
                ui.painter().hline(hdr.x_range(), hdr.bottom() - 0.5, Stroke::new(1.0, th.border()));
                if icons::button(ui, &th, Id::new("sidebar_split"), split, "Dividir panel a la derecha", icons::split) {
                    app.do_action(Action::SplitRight, &ctx);
                }
                let presp = ui.interact(plus, Id::new("sidebar_new_menu"), Sense::click());
                // Botón fantasma: sin fondo; sólo cambia el color del trazo.
                let popup_open = egui::Popup::is_id_open(&ctx, egui::Popup::default_response_id(&presp));
                let pcolor = if presp.hovered() || popup_open { th.foreground } else { th.muted() };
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
            ui.add_space(10.0);

            // ---------------------------------------------------------- filas
            let mut clicked: Option<u64> = None;
            let mut close_tab: Option<u64> = None;
            let mut close_ws: Option<usize> = None;
            let mut ungroup_ws: Option<usize> = None;
            let mut rename_tab: Option<u64> = None;
            let mut rename_ws: Option<usize> = None;
            let mut start_cmd_tab: Option<u64> = None;
            let mut start_ws: Option<usize> = None;
            let mut stop_ws: Option<usize> = None;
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
                        ui.add_space(CARD_GAP); // separación entre tarjetas
                    }
                    // Un workspace está activo si alguna de sus pestañas lo está.
                    let active = active_id.map(|a| row.tab_ids.contains(&a)).unwrap_or(false)
                        && !app.settings_selected;
                    // Fuentes y alto: se miden ANTES de reservar el rect.
                    let title_font = if active { app.ui_bold(0.0) } else { app.ui_font(0.0) };
                    let size = title_font.size;
                    let path_font = FontId::monospace((size * PATH_SCALE).max(9.0));
                    let cmd_font = path_font.clone();
                    let line_h = |f: &FontId| ui.painter().layout_no_wrap("Hg".into(), f.clone(), Color32::WHITE).size().y;
                    let (title_h, path_h, cmd_h) = (line_h(&title_font), line_h(&path_font), line_h(&path_font));
                    let line = crate::services::status_line(row.needs, !row.services.is_empty(), active, row.last_cmd.is_some());
                    let plan = {
                        let painter = ui.painter();
                        let medir = |s: &str| painter.layout_no_wrap(s.to_string(), path_font.clone(), Color32::WHITE).size().x;
                        let ancho_rama = (!row.branch.is_empty()).then(|| medir(&row.branch) + BRANCH_ICON_W);
                        let ancho_cambios = git_changes_width(painter, path_font.clone(), row.insertions, row.deletions);
                        let disponible = ui.available_width() - 2.0 * CARD_PAD - TITLE_INDENT;
                        plan_path_row(&medir, &row.path, ancho_rama, ancho_cambios, disponible)
                    };
                    let card_h = card_height(title_h, path_h, plan.branch_line, line.map(|_| cmd_h), row.info.is_some(), row.start_n > 0, row.bar.is_some());
                    let slot = ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::hover()).0;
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
                    let hovered = ui.rect_contains_pointer(rect)
                        || (app.debug_hover_first_card && row_rects.is_empty());

                    let fonts = CardFonts {
                        title: title_font,
                        path: path_font,
                        cmd: cmd_font,
                        title_h,
                        path_h,
                        cmd_h,
                        plan,
                    };
                    let hits = paint_card(ui, &th, row, rect, active, hovered, in_center, line, &fonts);
                    let (fill, close_rect) = (hits.fill, hits.close);
                    let mut swallowed = false;
                    if let Some(pr) = hits.start {
                        let tip = format!("Levanta: {}", row.start_names.join(", "));
                        let presp = ui.interact(pr, id.with("start"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
                        if presp.clicked() {
                            start_ws = row.workspace;
                        }
                        swallowed |= presp.hovered();
                    }
                    if let Some(sr) = hits.status {
                        let tip = format!("Fallaron: {}", row.failed_names.join(", "));
                        let sresp = ui.interact(sr, id.with("svc"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
                        if sresp.clicked() {
                            clicked = row.failed_first;
                        }
                        swallowed |= sresp.hovered();
                    }
                    if let (Some(lr), Some(Info::Link(u))) = (hits.link, &row.info) {
                        let lresp = ui.interact(lr, id.with("link"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Abrir {}", u.url));
                        if lresp.clicked() {
                            let cwd = app.panes.get(&app.tabs.iter().find(|t| t.id == row.active_id).map_or(0, |t| t.focused)).map(|p| p.cwd.clone()).unwrap_or_default();
                            crate::links::open_link(&crate::links::LinkTarget::Url(u.url.clone()), &cwd, &app.settings.editor_command);
                        }
                        swallowed |= lresp.hovered();
                    }
                    // Registrar siempre el botón: si sólo se registrara en
                    // hover, el primer clic se pierde al cambiar el foco.
                    let cresp = ui.interact(close_rect, id.with("close"), Sense::click());
                    if hovered {
                        // La × tapa el indicador de estado mientras el puntero está encima.
                        ui.painter().rect_filled(close_rect, icons::BTN_RADIUS, fill);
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
                    } else if resp.clicked() && !swallowed {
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
                            if row.start_n > 0 && ui.button(format!("Levantar todo ({})", row.start_n)).clicked() {
                                start_ws = Some(wi);
                                ui.close();
                            }
                            if row.stop_m > 0 && ui.button(format!("Detener todo ({})", row.stop_m)).clicked() {
                                stop_ws = Some(wi);
                                ui.close();
                            }
                            if ui.button("Comando de inicio de la pestaña activa…").clicked() {
                                start_cmd_tab = Some(row.active_id);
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
                            if ui.button("Comando de inicio…").clicked() {
                                start_cmd_tab = Some(row.active_id);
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
                            CARD_RADIUS,
                            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 150),
                        );
                    }
                    row_rects.push((*i, rect));
                }

                // ------------------------------------- fila de Configuración
                if app.settings_view.is_some() {
                    if !rows.is_empty() {
                        ui.add_space(CARD_GAP);
                    }
                    let slot = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover()).0;
                    let rect = slot;
                    let id = Id::new("sidebar_settings");
                    let resp = ui.interact(rect, id, Sense::click());
                    let active = app.settings_selected;
                    let hovered = ui.rect_contains_pointer(rect);
                    // Configuración usa la misma tarjeta que las pestañas.
                    let (fill, edge, edge_w) = card_colors(&th, None, active, hovered);
                    ui.painter().rect_filled(rect, CARD_RADIUS, fill);
                    ui.painter().rect_stroke(rect, CARD_RADIUS, Stroke::new(edge_w, edge), StrokeKind::Inside);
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
            if let Some(id) = start_cmd_tab {
                if let Some(i) = app.tab_index(id) {
                    let text = app.start_command_prefill(i);
                    app.overlay = Overlay::StartCommand { index: i, text };
                }
            }
            if let Some(wi) = start_ws {
                app.start_workspace(wi);
            }
            if let Some(wi) = stop_ws {
                app.stop_workspace(wi);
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

    fn buffer(text: &str) -> crate::term::OutputBuffer {
        let mut b = crate::term::OutputBuffer::new();
        for l in text.lines() {
            b.lines.push(l.chars().map(|ch| crate::term::Cell { ch, style: Default::default() }).collect());
        }
        b
    }

    #[test]
    fn cuenta_avisos_del_ultimo_bloque() {
        let con = buffer("RESULTADO\n✓ listo\n⚠ service_key está vacío\n  Complétalo antes de guardar.\n⚠ otro aviso\n");
        assert_eq!(parse_warnings(&con), 2);
        assert_eq!(parse_warnings(&buffer("hola\nmundo\n")), 0);
        assert_eq!(warnings_label(1), "1 aviso");
        assert_eq!(warnings_label(3), "3 avisos");
        // Con caché de segmentos se usa esa en vez de reparsear.
        use crate::structured::Segment;
        let segs = vec![
            Segment::Warning { title: "a".into(), detail: vec![] },
            Segment::Text(0..1),
            Segment::Warning { title: "b".into(), detail: vec![] },
        ];
        assert_eq!(count_warnings(&segs), 2);
    }

    #[test]
    fn indicador_respeta_la_prioridad() {
        use crate::notify::FinishMark;
        let m = Some(FinishMark::Succeeded);
        // «Te necesita» manda sobre avisos, falla y todo lo demás.
        assert_eq!(pick_indicator(true, 2, Some(1), true, true, m), Indicator::NeedsYou);
        assert_eq!(pick_indicator(true, 0, None, false, false, None), Indicator::NeedsYou);
        assert_eq!(pick_indicator(false, 2, Some(1), true, true, m), Indicator::Warnings(2));
        assert_eq!(pick_indicator(false, 0, Some(3), true, true, m), Indicator::Failed(3));
        assert_eq!(pick_indicator(false, 0, None, true, true, m), Indicator::ActiveDot);
        assert_eq!(pick_indicator(false, 0, None, false, true, m), Indicator::RunningDot);
        assert_eq!(pick_indicator(false, 0, None, false, false, m), Indicator::FinishDot(FinishMark::Succeeded));
        assert_eq!(pick_indicator(false, 0, None, false, false, None), Indicator::None);
    }

    #[test]
    fn la_linea_de_servidor_prioriza_el_puerto_ocupado() {
        let url = crate::services::ServerUrl { port: 3000, url: "http://localhost:3000".into() };
        assert_eq!(pick_info(Some(Some(3000)), Some(url.clone())), Some(Info::Busy("Puerto 3000 ocupado".into())));
        assert_eq!(pick_info(Some(None), None), Some(Info::Busy("Puerto ocupado".into())));
        assert_eq!(pick_info(None, Some(url.clone())), Some(Info::Link(url)));
        assert_eq!(pick_info(None, None), None);
    }

    #[test]
    fn barra_de_progreso_solo_en_curso() {
        use crate::term::Progress;
        assert_eq!(bar_for(false, Some(Progress::Normal(50)), true), None);
        assert_eq!(bar_for(true, None, true), Some(Bar::Indeterminate));
        assert_eq!(bar_for(true, Some(Progress::Indeterminate), false), Some(Bar::Indeterminate));
        assert_eq!(bar_for(true, Some(Progress::Normal(60)), false), Some(Bar::Percent(60, Progress::Normal(60))));
        // Sin progreso informado y sin salida reciente (servidor quieto,
        // Claude esperando tu mensaje): sin barra.
        assert_eq!(bar_for(true, None, false), None);
    }

    #[test]
    fn segmento_indeterminado_mide_30_por_ciento_y_se_desliza() {
        let w = 200.0;
        // A mitad del recorrido el segmento está entero dentro de la pista.
        let (a, b) = indeterminate_span(w, 0.7);
        assert!((b - a - w * 0.3).abs() < 0.01, "{a} {b}");
        for t in [0.0, 0.3, 0.9, 1.3] {
            let (a, b) = indeterminate_span(w, t);
            assert!(a >= 0.0 && b <= w && a <= b);
        }
        assert!(indeterminate_span(w, 1.0).0 > indeterminate_span(w, 0.5).0);
    }

    #[test]
    fn alto_de_tarjeta_crece_con_el_contenido() {
        let base = card_height(14.0, 12.0, false, None, false, false, false);
        assert_eq!(base, 2.0 * CARD_PAD + 14.0 + LINE_GAP + 12.0);
        assert!(card_height(14.0, 12.0, false, Some(11.0), false, false, false) > base);
        assert_eq!(card_height(14.0, 12.0, false, None, false, false, true), base + BLOCK_GAP + PROGRESS_H);
        assert_eq!(card_height(14.0, 12.0, true, None, false, false, false), base + LINE_GAP + 12.0);
        // La línea de servidor suma su alto y más aire si va bajo la caja de estado.
        assert_eq!(card_height(14.0, 12.0, false, None, true, false, false), base + LINE_GAP + 12.0);
        assert_eq!(
            card_height(14.0, 12.0, false, Some(11.0), true, false, false),
            card_height(14.0, 12.0, false, Some(11.0), false, false, false) + BLOCK_GAP + 12.0
        );
    }

    #[test]
    fn alto_de_tarjeta_suma_el_boton_levantar() {
        let base = card_height(14.0, 12.0, false, None, false, false, false);
        assert_eq!(card_height(14.0, 12.0, false, None, false, true, false), base + BLOCK_GAP + start_btn_h(12.0));
    }

    #[test]
    fn abrevia_carpetas_intermedias() {
        assert_eq!(abbreviate_path("~/dev/proyectos/terminal-studio").as_deref(), Some("~/…/terminal-studio"));
        assert_eq!(abbreviate_path("/usr/local/bin").as_deref(), Some("/…/bin"));
        assert_eq!(abbreviate_path("~/dev"), None);
        assert_eq!(abbreviate_path("~"), None);
        assert_eq!(last_component("~/dev/terminal-studio"), "terminal-studio");
        assert_eq!(last_component("~"), "~");
    }

    #[test]
    fn fila_de_ruta_nunca_corta_a_media_palabra() {
        let medir = |s: &str| s.chars().count() as f32 * 10.0;
        let ruta = "~/dev/terminal-studio";
        let rama = Some(5.0 * 10.0 + 16.0);
        let todo = plan_path_row(&medir, ruta, rama, 40.0, 1000.0);
        assert_eq!(todo, PathPlan { path: ruta.into(), branch_inline: true, branch_line: false });
        let abreviada = plan_path_row(&medir, ruta, rama, 40.0, 320.0);
        assert_eq!(abreviada.path, "~/…/terminal-studio");
        assert!(abreviada.branch_inline);
        let rama_aparte = plan_path_row(&medir, ruta, rama, 40.0, 200.0);
        assert!(rama_aparte.branch_line && !rama_aparte.branch_inline);
        assert_eq!(rama_aparte.path, "~/…/terminal-studio");
        let solo_ultimo = plan_path_row(&medir, ruta, None, 0.0, 170.0);
        assert_eq!(solo_ultimo.path, "terminal-studio");
        assert!(!solo_ultimo.branch_line);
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
