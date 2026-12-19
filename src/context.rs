//! Chips de contexto y sus selectores emergentes, anclados al chip que los
//! abre. Los selectores son paneles flotantes de una sola pieza, con el
//! lenguaje visual de las tarjetas de la barra lateral: cabecera con título y
//! contador, buscador con lupa, lista (y vista previa) y pie. También contiene
//! la lógica pura de ordenado/filtrado para poder probarla sin depender de la
//! interfaz.

use crate::widgets::TipExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Align2, Id, Key, Modifiers, Pos2, Rect, Sense, UiBuilder, vec2};

use crate::app::{App, Overlay, OrigenComando, PickerKind};
use crate::icons;
use crate::model::PaneId;
use crate::pane_ui::{StatusClick, statusline_click};
use crate::widgets;

/// Columna de texto de las filas y del prompt (medida desde el borde de la caja).
const TEXT_X: f32 = widgets::FLOAT_TEXT_X;
/// Centro de la columna del icono, medido desde el borde de la caja.
const ICON_CX: f32 = widgets::FLOAT_ICON_CX;
/// Espacio que el texto de una fila deja libre a la derecha: el texto nunca
/// queda bajo la barra de scroll.
const ROW_BAR_GAP: f32 = 16.0;
const MAX_ROWS_VISIBLE: usize = 10;
const MAX_POPUP_H: f32 = 400.0;

// ------------------------------------------------- selectores durante un programa
// `App::open_picker` bloquea los selectores cuando el panel enfocado corre un
// programa (tiene el teclado). La statusline sí los abre: guardamos en los
// datos temporales del Context si el selector se abrió en ese estado y en qué
// panel, para que la elección aplique el efecto correcto sin tocar app.rs.

const PICKER_RUNNING: &str = "statusline_picker_running";
const PICKER_PANE: &str = "statusline_picker_pane";
const CHECKOUT_RESULTS: &str = "statusline_checkout_results";
const NOTICE_PREFIX: &str = "statusline_notice";

#[derive(Clone, Debug)]
struct CheckoutDone {
    pane: Option<PaneId>,
    branch: String,
    error: Option<String>,
}

fn set_picker_context(ctx: &egui::Context, running: bool, pane: Option<PaneId>) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new(PICKER_RUNNING), running);
        d.insert_temp(Id::new(PICKER_PANE), pane);
    });
}

fn picker_running(ctx: &egui::Context) -> bool {
    // Depuración: TS_FORCE_RUNNING_NOTE=1 fuerza las notas de "programa en
    // curso" en los selectores para poder revisarlas sin lanzar un proceso.
    if std::env::var("TS_FORCE_RUNNING_NOTE").as_deref() == Ok("1") {
        return true;
    }
    ctx.data(|d| d.get_temp::<bool>(Id::new(PICKER_RUNNING))).unwrap_or(false)
}

fn picker_pane(ctx: &egui::Context) -> Option<PaneId> {
    ctx.data(|d| d.get_temp::<Option<PaneId>>(Id::new(PICKER_PANE))).flatten()
}

/// Igual que `App::open_picker`, pero sin la guardia de `focused_raw_mode`:
/// la statusline abre el selector aunque haya un programa en curso.
pub(crate) fn open_statusline_picker(app: &mut App, ctx: &egui::Context, kind: PickerKind) {
    let pane = app.tabs.get(app.active).map(|t| t.focused);
    let running = pane
        .and_then(|id| app.panes.get(&id))
        .map(|p| p.is_running() || p.in_alt_screen())
        .unwrap_or(false);
    let anchor = app
        .chip_anchors
        .get(&kind)
        .copied()
        .or(app.input_anchor)
        .unwrap_or_else(|| Rect::from_min_size(Pos2::new(20.0, 200.0), vec2(200.0, 20.0)));
    let cwd = app.focused_pane().map(|p| p.cwd.clone()).unwrap_or_default();
    app.overlay = match kind {
        PickerKind::Node => {
            let items = nvm_versions();
            let active = app.focused_pane().map(|p| p.node_version.clone()).unwrap_or_default();
            let selected = items.iter().position(|v| version_eq(v, &active)).unwrap_or(0);
            Overlay::NodePicker { items, selected, anchor, active }
        }
        PickerKind::Dir => {
            let selected = if list_dir_entries(&cwd, "").is_empty() { 0 } else { 1 };
            Overlay::DirPicker { query: String::new(), selected, anchor }
        }
        PickerKind::Branch => {
            let items = crate::git::branches(&cwd);
            let current = app.focused_pane().map(|p| p.git_branch.clone()).unwrap_or_default();
            let selected = items.iter().position(|b| name_eq(b, &current)).unwrap_or(0);
            Overlay::BranchPicker { query: String::new(), selected, anchor, current }
        }
    };
    app.picker_rect = None;
    app.picker_opened_frame = app.frames;
    app.focus_input = false;
    set_picker_context(ctx, running, pane);
}

/// Aviso temporal en la statusline (4 s), para errores del checkout en segundo
/// plano sin bloquear la interfaz.
pub(crate) fn statusline_notice(ctx: &egui::Context, pane: PaneId) -> Option<String> {
    let entry: Option<(String, Instant)> = ctx.data(|d| d.get_temp(Id::new((NOTICE_PREFIX, pane))));
    entry.and_then(|(msg, at)| (at.elapsed() < Duration::from_secs(4)).then_some(msg))
}

fn set_statusline_notice(ctx: &egui::Context, pane: PaneId, msg: String) {
    let msg: String = msg.trim().chars().take(90).collect();
    ctx.data_mut(|d| d.insert_temp(Id::new((NOTICE_PREFIX, pane)), (msg, Instant::now())));
    ctx.request_repaint_after(Duration::from_secs(4));
}

/// Recoge los resultados del hilo de `git checkout` y refresca el panel en el
/// hilo de la interfaz (donde sí podemos tocar `App`).
fn drain_checkouts(app: &mut App, ctx: &egui::Context) {
    let key = Id::new(CHECKOUT_RESULTS);
    let done: Vec<CheckoutDone> = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    if done.is_empty() {
        return;
    }
    ctx.data_mut(|d| d.remove_temp::<Vec<CheckoutDone>>(key));
    for r in done {
        let Some(id) = r.pane else { continue };
        let Some(p) = app.panes.get_mut(&id) else { continue };
        if let Some(err) = r.error {
            set_statusline_notice(ctx, id, err);
        } else {
            p.git_branch = if r.branch == "HEAD" { "desvinculado".into() } else { r.branch };
            p.invalidate_git();
            p.request_git_status(ctx, true);
        }
    }
}

/// Carpeta/archivo elegido en el selector, con un programa en curso o sin él.
fn apply_dir_pick(app: &mut App, ctx: &egui::Context, path: String, is_dir: bool) {
    close(app);
    match statusline_click(PickerKind::Dir, picker_running(ctx), is_dir) {
        StatusClick::Picker => {
            if let Some(id) = app.focused_pane_id() {
                if is_dir {
                    app.ejecutar(id, OrigenComando::Selector, &format!("cd {}", shell_quote(&path)));
                } else {
                    let text = if path.contains(' ') { shell_quote(&path) } else { path };
                    if let Some(p) = app.panes.get_mut(&id) {
                        p.input.push_str(&text);
                    }
                    app.cursor_to_end = true;
                }
            }
        }
        StatusClick::NewTab => app.new_tab(ctx, Some(PathBuf::from(path))),
        StatusClick::CopyPath => ctx.copy_text(path),
        StatusClick::CheckoutBackground => {}
    }
}

/// Versión de Node elegida: `nvm use` en el shell, o en una pestaña nueva
/// (mismo cwd) si el panel original tiene un programa en curso.
fn apply_node_pick(app: &mut App, ctx: &egui::Context, version: String) {
    close(app);
    match statusline_click(PickerKind::Node, picker_running(ctx), true) {
        StatusClick::Picker => {
            if let Some(id) = app.focused_pane_id() {
                app.ejecutar(id, OrigenComando::Selector, &format!("nvm use {version}"));
            }
        }
        StatusClick::NewTab => {
            let cwd = picker_pane(ctx)
                .and_then(|id| app.panes.get(&id).map(|p| p.cwd.clone()))
                .or_else(|| app.focused_pane().map(|p| p.cwd.clone()))
                .unwrap_or_default();
            app.new_tab(ctx, Some(cwd));
            // `Pane::run` encola el comando si el shell de la pestaña nueva
            // todavía no está listo.
            let pane = app.tabs.get(app.active).map(|t| t.focused);
            if let Some(id) = pane {
                app.ejecutar(id, OrigenComando::Selector, &format!("nvm use {version}"));
            }
        }
        StatusClick::CopyPath | StatusClick::CheckoutBackground => {}
    }
}

/// Rama elegida: `git checkout` en el shell o en segundo plano.
fn apply_branch_pick(app: &mut App, ctx: &egui::Context, branch: String) {
    close(app);
    match statusline_click(PickerKind::Branch, picker_running(ctx), true) {
        StatusClick::Picker => {
            if let Some(id) = app.focused_pane_id() {
                app.ejecutar(id, OrigenComando::Selector, &format!("git checkout {}", shell_quote(&branch)));
            }
        }
        StatusClick::CheckoutBackground => {
            let pane = picker_pane(ctx).or_else(|| app.tabs.get(app.active).map(|t| t.focused));
            let cwd = pane
                .and_then(|id| app.panes.get(&id))
                .map(|p| p.cwd.clone())
                .unwrap_or_default();
            let ctx_bg = ctx.clone();
            std::thread::spawn(move || {
                let mut cmd = std::process::Command::new("git");
                crate::updates::hide_console(&mut cmd);
                let outcome = cmd
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .env("GIT_OPTIONAL_LOCKS", "0")
                    .arg("-C")
                    .arg(&cwd)
                    .arg("checkout")
                    .arg(&branch)
                    .output();
                let error = match outcome {
                    Ok(out) if out.status.success() => None,
                    Ok(out) => {
                        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                        Some(if stderr.is_empty() { "git checkout falló".to_string() } else { stderr })
                    }
                    Err(e) => Some(format!("No se pudo ejecutar git: {e}")),
                };
                let done = CheckoutDone { pane, branch, error };
                ctx_bg.data_mut(|d| {
                    let mut q: Vec<CheckoutDone> = d.get_temp(Id::new(CHECKOUT_RESULTS)).unwrap_or_default();
                    q.push(done);
                    d.insert_temp(Id::new(CHECKOUT_RESULTS), q);
                });
                ctx_bg.request_repaint();
            });
        }
        StatusClick::NewTab | StatusClick::CopyPath => {}
    }
}

/// Compara versiones normalizando espacios y el prefijo `v` opcional.
pub fn version_eq(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_start_matches(|c| c == 'v' || c == 'V').to_lowercase();
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

/// Compara nombres (ramas) ignorando espacios sobrantes.
pub fn name_eq(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && a.trim() == b.trim()
}

/// Ordena `vX.Y.Z` de mayor a menor (semver descendente). Lo que no pueda
/// parsearse se ordena al final, por texto.
pub fn version_key(v: &str) -> (u64, u64, u64, String) {
    let s = v.strip_prefix('v').unwrap_or(v);
    let mut parts = s.split('.');
    let num = |p: Option<&str>| -> u64 {
        p.unwrap_or("")
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0)
    };
    (num(parts.next()), num(parts.next()), num(parts.next()), v.to_string())
}

pub fn sort_versions(versions: &mut [String]) {
    versions.sort_by(|a, b| version_key(b).cmp(&version_key(a)));
}

/// Carpetas instaladas por nvm en `~/.nvm/versions/node`, semver DESC.
pub fn nvm_versions() -> Vec<String> {
    let mut out = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let dir = home.join(".nvm").join("versions").join("node");
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                if !e.path().is_dir() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if name.strip_prefix('v').map(|s| s.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(false) {
                    out.push(name);
                }
            }
        }
    }
    sort_versions(&mut out);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Filtra por subcadena sin distinción de mayúsculas, excluye ocultos salvo
/// que la búsqueda empiece por ".", ordena carpetas antes que archivos y cada
/// grupo por nombre (orden de bytes). Máximo 500 entradas.
pub fn filter_entries(entries: impl IntoIterator<Item = DirEntry>, query: &str) -> Vec<DirEntry> {
    let q = query.to_lowercase();
    let show_hidden = query.starts_with('.');
    let mut out: Vec<DirEntry> = entries
        .into_iter()
        .filter(|e| (show_hidden || !e.name.starts_with('.')) && e.name.to_lowercase().contains(&q))
        .collect();
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    out.truncate(500);
    out
}

pub fn list_dir_entries(cwd: &Path, query: &str) -> Vec<DirEntry> {
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(cwd) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            entries.push(DirEntry { path: e.path(), name, is_dir: e.path().is_dir() });
        }
    }
    filter_entries(entries, query)
}

// ------------------------------------- navegación dentro del selector de dirs
// Funciones puras: el estado de navegación (`browse_dir`) vive en los datos
// temporales del `Context`, así que la decisión de cada tecla se puede probar
// sin construir la interfaz.

/// Fila especial que ocupa el índice 0 de la lista (antes de "..").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirRow {
    /// "✓ Ir a esta carpeta": ejecuta la acción sobre `browse_dir`.
    GoHere,
    /// ".. (Directorio superior)": sube dentro del popup.
    Parent,
    /// Entrada real del directorio (índice dentro del vector filtrado).
    Entry(usize),
}

/// Fila correspondiente a un índice visual de la lista.
pub fn dir_row_at(index: usize, entries: &[DirEntry]) -> Option<DirRow> {
    match index {
        0 => Some(DirRow::GoHere),
        1 => Some(DirRow::Parent),
        i => entries.get(i - 2).map(|_| DirRow::Entry(i - 2)),
    }
}

/// Sube un nivel. En `/` (o si la ruta no tiene padre) no sube más.
pub fn nav_parent(dir: &Path) -> PathBuf {
    dir.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.to_path_buf())
}

/// Entra en una carpeta hija dentro del popup (sin ejecutar nada).
pub fn nav_enter(dir: &Path, name: &str) -> PathBuf {
    dir.join(name)
}

/// Acción que debe ejecutar el selector tras una tecla o un clic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirNav {
    /// Cambiar `browse_dir` sin tocar el shell.
    Browse(PathBuf),
    /// Subir a la carpeta padre sin tocar el shell.
    Up(PathBuf),
    /// Ejecutar la acción del chip (`cd` / pestaña / copiar) sobre esta ruta.
    Go(PathBuf),
    /// Insertar/copiar la ruta de un archivo.
    Pick(PathBuf),
}

/// Decisión pura de Enter / → / ⌘Enter sobre la fila activa.
/// `go` representa ⌘Enter o Shift+Enter: ir a `browse_dir`, o directamente a
/// la carpeta seleccionada cuando la fila activa es una carpeta.
pub fn dir_enter_action(browse_dir: &Path, entries: &[DirEntry], sel: usize, go: bool) -> DirNav {
    let row = dir_row_at(sel, entries);
    if go {
        if let Some(DirRow::Entry(i)) = row {
            if let Some(e) = entries.get(i) {
                if e.is_dir {
                    return DirNav::Go(e.path.clone());
                }
            }
        }
        return DirNav::Go(browse_dir.to_path_buf());
    }
    match row {
        Some(DirRow::GoHere) | None => DirNav::Go(browse_dir.to_path_buf()),
        Some(DirRow::Parent) => DirNav::Up(nav_parent(browse_dir)),
        Some(DirRow::Entry(i)) => match entries.get(i) {
            Some(e) if e.is_dir => DirNav::Browse(e.path.clone()),
            Some(e) => DirNav::Pick(e.path.clone()),
            None => DirNav::Go(browse_dir.to_path_buf()),
        },
    }
}

/// Clic sobre una fila: «Ir a esta carpeta» actúa con un clic; el resto sólo
/// se selecciona, y con doble clic hace lo mismo que →.
pub fn dir_click_action(browse_dir: &Path, entries: &[DirEntry], index: usize, double: bool) -> Option<DirNav> {
    match dir_row_at(index, entries) {
        Some(DirRow::GoHere) => Some(DirNav::Go(browse_dir.to_path_buf())),
        _ if double => Some(dir_enter_action(browse_dir, entries, index, false)),
        _ => None,
    }
}

/// Ruta para el título del Prompt: la casa se acorta a `~`.
/// La salida usa siempre `/` (separador consistente) aunque en Windows `Path`
/// construya las rutas con `\\`: así el título es idéntico en ambos sistemas.
pub fn short_dir_path(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = path.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "~".to_string();
            }
            let parts: Vec<String> = rest
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .filter(|p| !p.is_empty())
                .collect();
            if !parts.is_empty() {
                return format!("~/{}", parts.join("/"));
            }
        }
    }
    path.to_string_lossy().replace('\\', "/")
}

/// "…/backend/proyecto" cuando la ruta tiene más de tres componentes.
/// Acepta ambos separadores para que también acorte rutas de Windows.
pub fn short_chip_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.len() > 3 {
        format!("…/{}", parts[parts.len() - 2..].join("/"))
    } else {
        path.to_string()
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

// ------------------------------------------------------------ Layout flotante

/// Tamaño, ancla y visibilidad de vista previa de un selector anclado a su
/// chip (pivot LEFT_BOTTOM). El flotante queda dentro del panel enfocado, así
/// que nunca cruza un divisor; si el panel es estrecho se oculta la vista
/// previa del selector de directorios. `title`/`note` se usan para ensanchar
/// el popup lo justo y que ambas etiquetas quepan en el borde superior.
fn popup(
    app: &App,
    ctx: &egui::Context,
    kind: PickerKind,
    id: &'static str,
    saved: Rect,
    width: f32,
    rows: usize,
    title: &str,
    note: Option<&str>,
) -> (egui::Area, f32, f32, bool) {
    let screen = ctx.content_rect();
    let pane = app
        .tabs
        .get(app.active)
        .and_then(|t| app.pane_rects.get(&t.focused).copied())
        .unwrap_or(screen);
    let chip = app.chip_anchors.get(&kind).copied().unwrap_or(saved);
    // Sin 640 px en el panel no caben listas y vista previa con holgura.
    let preview = kind != PickerKind::Dir
        || (pane.width() >= 640.0 && (screen.width() - 2.0 * widgets::FLOAT_PAD) >= 640.0);
    let margin = widgets::FLOAT_PAD;
    let max_w = (pane.width() - 2.0 * margin).max(200.0)
        .min((screen.width() - 2.0 * margin).max(200.0));
    // Ensanchar lo justo para que el título y la nota quepan en la cabecera.
    // Si el panel no da más de sí, se queda en max_w y el título se recorta.
    let labels_w = note
        .filter(|n| !n.is_empty())
        .map(|n| widgets::float_labels_width(ctx, app, title, n))
        .unwrap_or(0.0);
    let w = width.max(labels_w).min(max_w).max(200.0);
    let x = chip.left().clamp(
        pane.left() + margin,
        (pane.right() - margin - w).max(pane.left() + margin),
    );
    let row_h = widgets::float_row_h(ctx, app);
    let content_h = rows.min(MAX_ROWS_VISIBLE) as f32 * row_h;
    let h = (content_h + widgets::float_overhead(ctx, app))
        .min((pane.height() - 2.0 * margin).max(row_h * 3.0))
        .min(MAX_POPUP_H);
    let bottom = (chip.top() - widgets::FLOAT_TO_STATUS_GAP)
        .min(pane.bottom() - widgets::FLOAT_TO_STATUS_GAP)
        .max(pane.top() + h);
    let area = egui::Area::new(Id::new(id))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(x, bottom));
    (area, w, h, preview)
}

/// Rectángulos de un selector: panel único con cabecera, buscador, lista y
/// vista previa opcional, más el pie.
pub(crate) struct PickerBoxes {
    /// Panel exterior (incluye su padding): también zona clickeable del popup.
    pub shell: Rect,
    /// Rect del buscador (donde va el campo y el caret).
    pub prompt: Rect,
    /// Área de las filas (incluye su padding vertical).
    pub results: Rect,
    /// Área del `ScrollArea` de la lista: igual a `results`, pero con el margen
    /// derecho que aloja la barra de scroll cuando hay vista previa.
    pub scope: Rect,
    pub preview: Option<Rect>,
    /// Filas que no caben en la lista.
    pub hidden: usize,
}

/// Dibuja el panel del selector y devuelve sus rectángulos interiores.
/// `count` y `note` van a la derecha de la cabecera; el pie muestra «↓ N más»
/// si hay filas ocultas y la ayuda de teclado.
#[allow(clippy::too_many_arguments)]
pub(crate) fn picker_boxes(
    ui: &mut egui::Ui,
    app: &App,
    outer: Rect,
    title: &str,
    count: Option<&str>,
    total: usize,
    preview: bool,
    note: Option<&str>,
) -> PickerBoxes {
    picker_boxes_impl(ui, app, outer, title, count, total, preview, note, widgets::FLOAT_HELP)
}

/// Variante con la ayuda del pie elegida por el llamador (de más larga a más corta).
#[allow(clippy::too_many_arguments)]
fn picker_boxes_impl(
    ui: &mut egui::Ui,
    app: &App,
    outer: Rect,
    title: &str,
    count: Option<&str>,
    total: usize,
    preview: bool,
    note: Option<&str>,
    help: &[&str],
) -> PickerBoxes {
    let ctx = ui.ctx();
    let row_h = widgets::float_row_h(ctx, app);
    let th = &app.theme;
    let pad = widgets::FLOAT_PAD;
    let inner = Rect::from_min_max(
        Pos2::new(outer.left() + pad, outer.top() + pad),
        Pos2::new(outer.right() - pad, outer.bottom() - pad),
    );
    // Cabecera: título a la izquierda, contador y nota a la derecha.
    let header = Rect::from_min_max(
        inner.left_top(),
        Pos2::new(inner.right(), inner.top() + widgets::float_header_h(ctx, app)),
    );
    // Buscador, con su regla inferior de lado a lado del panel.
    let search_top = header.bottom() + widgets::FLOAT_GAP;
    let prompt = Rect::from_min_max(
        Pos2::new(inner.left(), search_top),
        Pos2::new(inner.right(), search_top + widgets::float_prompt_box_h(ctx, app)),
    );
    // Lista (y vista previa) hasta dejar sitio para el pie.
    let list_top = prompt.bottom() + widgets::FLOAT_GAP;
    // El pie reserva su sitio antes de repartir filas: así `float_fit_rows`
    // devuelve justo las que pidió el llamador y el panel no crece ni corta.
    let footer_reserve = widgets::FLOAT_GAP + widgets::float_footer_h(ctx, app);
    // Al menos una fila de alto: el estado vacío necesita su propio espacio.
    let fit = widgets::float_fit_rows(inner.bottom() - list_top - footer_reserve, row_h).max(1);
    let more = total.saturating_sub(fit);
    crate::listnav::set_page_rows(ctx, fit);
    let list_bottom = list_top + widgets::float_box_h(fit, row_h);
    // Área visible de las filas: sin el aire vertical de arriba y de abajo, que
    // es el que garantiza que el panel no deje hueco bajo la última fila.
    let rows_top = list_top + widgets::FLOAT_INNER_PAD_Y;
    let rows_bottom = list_bottom - widgets::FLOAT_INNER_PAD_Y;
    let more_text = if more > 0 { format!("↓ {more} más") } else { String::new() };
    let has_footer = widgets::float_footer_has_text(
        ui.painter(), &app.ui_font(-1.0), inner.width(), &more_text, help,
    );
    // El panel se ajusta al contenido: sin hueco bajo la última fila ni bajo
    // el pie cuando no hay nada que decir ahí.
    let panel_bottom = if has_footer {
        list_bottom + widgets::FLOAT_GAP + widgets::float_footer_h(ctx, app) + pad
    } else {
        list_bottom + pad
    };
    let shell = Rect::from_min_max(outer.left_top(), Pos2::new(outer.right(), panel_bottom));
    widgets::float_panel(ui.painter(), th, shell);

    widgets::float_header(ui, app, header, title, count, note);
    widgets::hsep(ui.painter(), inner.left(), inner.right(), prompt.bottom() + 0.5, th);

    let (results, scope, prev) = if preview {
        let prev_w = (inner.width() * 0.42).min(320.0).max(180.0);
        let prev_left = inner.right() - prev_w;
        // Separador: 12 px de aire a su derecha y 8 a su izquierda, donde
        // también vive la barra de scroll de la lista.
        let sep_x = prev_left - widgets::FLOAT_PREVIEW_PAD;
        let list = Rect::from_min_max(
            Pos2::new(inner.left(), rows_top),
            Pos2::new(sep_x - widgets::FLOAT_COL_GAP, rows_bottom),
        );
        let scope = Rect::from_min_max(
            list.min,
            Pos2::new(list.right() + widgets::FLOAT_COL_GAP - 2.0, list.bottom()),
        );
        // La línea vertical se une en T con la regla del buscador y con la del
        // pie (o termina con la lista si no hay pie).
        let sep_bottom = if has_footer {
            list_bottom + widgets::FLOAT_GAP + 0.5
        } else {
            list_bottom
        };
        widgets::vsep(ui.painter(), sep_x, prompt.bottom() + 0.5, sep_bottom, th);
        // Etiqueta en la fila de cabecera, sobre su columna y alineada con los
        // iconos de sus elementos.
        ui.painter().text(
            Pos2::new(prev_left + widgets::FLOAT_INNER_PAD_X, header.center().y),
            Align2::LEFT_CENTER,
            "Vista previa",
            app.ui_font(-2.0),
            th.muted(),
        );
        let prev_rect = Rect::from_min_max(
            Pos2::new(prev_left, rows_top),
            Pos2::new(inner.right(), rows_bottom),
        );
        (list, scope, Some(prev_rect))
    } else {
        let list = Rect::from_min_max(
            Pos2::new(inner.left(), rows_top),
            Pos2::new(inner.right(), rows_bottom),
        );
        (list, list, None)
    };
    if has_footer {
        let foot = Rect::from_min_max(
            Pos2::new(inner.left(), list_bottom + widgets::FLOAT_GAP),
            Pos2::new(inner.right(), panel_bottom - pad),
        );
        widgets::float_footer(ui, app, foot, &more_text, help);
    }
    PickerBoxes { shell, prompt, results, scope, preview: prev, hidden: more }
}

/// Buscador del panel: lupa muda, texto y caret propio delgado en acento.
/// El caret se dibuja al final del texto; si el campo está vacío va antes del
/// placeholder y NO lo tapa (4 px de separación).
pub(crate) fn picker_prompt(
    app: &App,
    ui: &mut egui::Ui,
    inner: Rect,
    text: &mut String,
    hint: &str,
    id: Id,
) -> egui::Response {
    let th = &app.theme;
    let line_h = widgets::float_line_h(ui.ctx(), app);
    let icon = Rect::from_center_size(
        Pos2::new(inner.left() + widgets::FLOAT_ICON_CX, inner.center().y),
        vec2(widgets::FLOAT_ICON_W, widgets::FLOAT_ICON_W),
    );
    let text_x = inner.left() + widgets::FLOAT_TEXT_X;
    let field = Rect::from_min_max(
        Pos2::new(text_x, inner.top()),
        Pos2::new(inner.right(), inner.bottom()),
    );

    // Ocultamos el cursor nativo de egui: dibujamos el nuestro para que nunca
    // tape la primera letra del placeholder.
    let old_cursor = ui.visuals().text_cursor.stroke;
    ui.visuals_mut().text_cursor.stroke = egui::Stroke::NONE;
    // Mismo layout que `ui.put`, pero conservando el `TextEditOutput` para saber
    // dónde dibuja egui el texto una vez desplazado (texto más ancho que el campo).
    let out = ui
        .scope_builder(
            egui::UiBuilder::new().max_rect(field).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
            |ui| {
                egui::TextEdit::singleline(text)
                    .font(app.ui_font(0.0))
                    .text_color(th.foreground)
                    .frame(egui::Frame::NONE)
                    .align(Align2::LEFT_CENTER)
                    .desired_width(f32::INFINITY)
                    .id(id)
                    .show(ui)
            },
        )
        .inner;
    let resp = out.response.response;
    ui.visuals_mut().text_cursor.stroke = old_cursor;

    let p = ui.painter();
    let t = ui.ctx().input(|i| i.time);
    let alpha: f32 = 0.55 + 0.45 * (t * 1.6).sin().max(0.0) as f32;
    icons::search(p, icon, th.muted());

    // Vacío: el caret va justo a la izquierda del placeholder, que arranca en
    // la misma x que el texto escrito y el de las filas. Con texto, sigue al
    // cursor real de egui para que ←/→, Inicio/Fin y el clic se vean.
    let caret_x = if text.is_empty() {
        text_x - widgets::FLOAT_PROMPT_ACCENT_W - widgets::FLOAT_PROMPT_HINT_GAP
    } else {
        // Sin cursor aún (primer cuadro), al final del texto.
        let primary = out
            .state
            .cursor
            .range(&out.galley)
            .map_or_else(|| out.galley.end(), |r| r.primary);
        // Posición real del cursor en pantalla, con el desplazamiento de egui.
        (out.galley_pos.x - out.galley.rect.left() + out.galley.pos_from_cursor(primary).min.x)
            .clamp(field.left(), field.right() - widgets::FLOAT_PROMPT_ACCENT_W)
    };
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(caret_x, inner.center().y - line_h * 0.4),
            vec2(widgets::FLOAT_PROMPT_ACCENT_W, line_h * 0.8),
        ),
        0.0,
        th.accent.gamma_multiply(alpha),
    );
    if text.is_empty() {
        p.text(
            Pos2::new(text_x, inner.center().y),
            Align2::LEFT_CENTER, hint, app.ui_font(0.0), th.muted(),
        );
    }
    // Sólo si no lo tiene: pedirlo cada cuadro reinicia el filtro de teclas del
    // TextEdit y las flechas mueven el foco a otro widget.
    if !resp.has_focus() {
        resp.request_focus();
    }
    resp
}

/// Versión de sólo lectura del prompt (historial: el filtro lo escribe el
/// terminal); misma lupa muda y mismas columnas que el prompt editable.
pub(crate) fn picker_prompt_text(app: &App, ui: &mut egui::Ui, inner: Rect, text: &str, hint: &str) {
    let th = &app.theme;
    let p = ui.painter();
    let line_h = widgets::float_line_h(ui.ctx(), app);
    let text_x = inner.left() + widgets::FLOAT_TEXT_X;
    icons::search(
        p,
        Rect::from_center_size(
            Pos2::new(inner.left() + widgets::FLOAT_ICON_CX, inner.center().y),
            vec2(widgets::FLOAT_ICON_W, widgets::FLOAT_ICON_W),
        ),
        th.muted(),
    );
    let (label, color, caret_x) = if text.is_empty() {
        (hint, th.muted(), text_x - widgets::FLOAT_PROMPT_ACCENT_W - widgets::FLOAT_PROMPT_HINT_GAP)
    } else {
        (text, th.foreground, text_x + p.layout_no_wrap(
            text.to_string(), app.ui_font(0.0), th.foreground,
        ).size().x)
    };
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(caret_x, inner.center().y - line_h * 0.4),
            vec2(widgets::FLOAT_PROMPT_ACCENT_W, line_h * 0.8),
        ),
        0.0,
        th.accent,
    );
    let label_x = text_x;
    p.text(Pos2::new(label_x, inner.center().y), Align2::LEFT_CENTER, label, app.ui_font(0.0), color);
}

/// Fila de la lista: resaltado como una tarjeta de la barra lateral (radio 6,
/// a todo el ancho) y sin caret de selección.
fn row(ui: &mut egui::Ui, app: &App, rect: Rect, selected: bool) -> (Rect, egui::Response) {
    let resp = ui.allocate_rect(rect, Sense::click());
    widgets::float_row_bg(
        ui.painter(), &app.theme, rect, selected,
        resp.hovered() && crate::listnav::hover_armed(ui.ctx()),
    );
    (rect, resp)
}

/// Pinta `text` resaltando en acento bold cada coincidencia de `query`
/// (insensible a mayúsculas). Devuelve el ancho consumido. Usa
/// `to_ascii_lowercase` para que los offsets de bytes coincidan con el texto
/// original y no romper caracteres no ASCII.
fn paint_matched(
    p: &egui::Painter,
    app: &App,
    x: f32,
    y: f32,
    text: &str,
    query: &str,
    color: egui::Color32,
) -> f32 {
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

/// Icono en la columna fija de la fila (carpeta en acento, archivo en muted,
/// rama con `icons::branch`).
fn row_icon(p: &egui::Painter, app: &App, y: f32, left: f32, kind: RowIcon, active: bool) {
    let th = &app.theme;
    let box_rect = Rect::from_center_size(
        Pos2::new(left + ICON_CX, y),
        vec2(widgets::FLOAT_ICON_W, widgets::FLOAT_ICON_W),
    );
    match kind {
        RowIcon::Folder => icons::folder(p, box_rect, th.accent),
        RowIcon::File => icons::file(p, box_rect, th.muted()),
        RowIcon::Branch => icons::branch(p, box_rect, if active { th.ansi[2] } else { th.muted() }),
        RowIcon::Up => icons::arrow_up(p, box_rect, th.muted()),
        RowIcon::Check => icons::check(p, box_rect, th.ansi[2], 1.6),
        RowIcon::Version => {
            if active {
                p.text(Pos2::new(box_rect.center().x, y), Align2::CENTER_CENTER, "●", app.ui_bold(0.0), th.ansi[2]);
            }
        }
    }
}

/// Pinta el texto de una fila recortado por la derecha (`ROW_BAR_GAP` antes del borde /
/// de la barra de scroll) y devuelve `true` si hubo que recortarlo, para que el
/// llamador pueda poner un tooltip con el nombre completo. La coincidencia de
/// la búsqueda se resalta sobre el texto visible.
fn paint_row_text(
    p: &egui::Painter,
    app: &App,
    rect: Rect,
    text: &str,
    query: &str,
    color: egui::Color32,
) -> bool {
    let max = (rect.width() - TEXT_X - ROW_BAR_GAP).max(0.0);
    let shown = widgets::truncate_right(p, text, app.ui_font(0.0), color, max);
    paint_matched(p, app, rect.left() + TEXT_X, rect.center().y, &shown, query, color);
    shown != text
}

/// Barra de scroll fina y siempre visible en los selectores.
fn thin_scrollbar(ui: &mut egui::Ui) {
    let scroll = &mut ui.style_mut().spacing.scroll;
    scroll.bar_width = 4.0;
    scroll.floating_width = 4.0;
    scroll.floating_allocated_width = 4.0;
    scroll.dormant_handle_opacity = 0.55;
    scroll.dormant_background_opacity = 0.2;
}


/// Línea de la vista previa: `icon` indica si es carpeta (`true`), archivo
/// (`false`) o una línea de texto sin icono (`None`).
struct PreviewItem {
    text: String,
    icon: Option<bool>,
}

/// Entradas de una carpeta (con icono) o primeras líneas de un archivo de
/// texto < 200 KB. Una carpeta vacía se marca con `(carpeta vacía)`.
fn preview_items(path: &Path, is_dir: bool) -> Vec<PreviewItem> {
    if is_dir {
        let mut names: Vec<(String, bool)> = std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with('.') {
                    None
                } else {
                    Some((n, e.path().is_dir()))
                }
            })
            .take(20)
            .collect();
        names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        if names.is_empty() {
            vec![PreviewItem { text: "(carpeta vacía)".into(), icon: None }]
        } else {
            names
                .into_iter()
                .map(|(text, dir)| PreviewItem { text, icon: Some(dir) })
                .collect()
        }
    } else {
        match std::fs::metadata(path) {
            Ok(m) if m.len() < 200 * 1024 => std::fs::read_to_string(path)
                .map(|s| {
                    let v: Vec<PreviewItem> = s
                        .lines()
                        .take(30)
                        .map(|l| PreviewItem { text: l.to_string(), icon: None })
                        .collect();
                    if v.is_empty() {
                        vec![PreviewItem { text: "(vacío)".into(), icon: None }]
                    } else {
                        v
                    }
                })
                .unwrap_or_else(|_| vec![PreviewItem { text: "(no se puede leer)".into(), icon: None }]),
            _ => vec![PreviewItem { text: "(binario o > 200 KB)".into(), icon: None }],
        }
    }
}

#[derive(Clone, Copy)]
enum RowIcon {
    Folder,
    File,
    Branch,
    Up,
    Check,
    Version,
}

fn outside_click(app: &App, ctx: &egui::Context) -> bool {
    let Some(r) = app.picker_rect else { return false };
    if app.frames <= app.picker_opened_frame + 1 {
        return false;
    }
    ctx.input(|i| i.pointer.latest_pos().map(|p| !r.contains(p)).unwrap_or(false) && i.pointer.any_pressed())
}

/// Teclas del selector de directorios. ⌘Enter / Shift+Enter se consumen antes
/// que Enter simple: `matches_logically` ignora Shift en el patrón sin
/// modificadores, así que el orden importa.
struct DirKeys {
    step: Option<crate::listnav::Step>,
    right: bool,
    left: bool,
    back: bool,
    enter: bool,
    go: bool,
    esc: bool,
}

fn dir_keys(ctx: &egui::Context, filter_empty: bool) -> DirKeys {
    // ⌘↵ / ⇧↵ ("ir aquí") se consumen antes que Enter y Tab; ⇧⇥ sube una fila.
    let go = ctx.input_mut(|i| {
        i.consume_key(Modifiers::COMMAND, Key::Enter) || i.consume_key(Modifiers::SHIFT, Key::Enter)
    });
    let extra = crate::listnav::read_extra(ctx, filter_empty);
    ctx.input_mut(|i| {
        // Enter y Tab eligen la carpeta navegada; → entra en la seleccionada.
        let enter = i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab);
        let left = filter_empty && i.consume_key(Modifiers::NONE, Key::ArrowLeft);
        let back = filter_empty && i.consume_key(Modifiers::NONE, Key::Backspace);
        DirKeys {
            step: extra.or_else(|| {
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(crate::listnav::Step::Up)
                } else if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(crate::listnav::Step::Down)
                } else {
                    None
                }
            }),
            right: i.consume_key(Modifiers::NONE, Key::ArrowRight),
            left,
            back,
            enter,
            go,
            esc: i.consume_key(Modifiers::NONE, Key::Escape),
        }
    })
}

/// Clave de los datos temporales donde vive `browse_dir` mientras el popup
/// sigue abierto (se reinicia al abrir uno nuevo, igual que el filtro).
fn dir_browse_id(app: &App) -> Id {
    Id::new(("dir_picker_browse_dir", app.picker_opened_frame))
}

fn close(app: &mut App) {
    app.overlay = Overlay::None;
    app.focus_input = true;
    app.picker_rect = None;
}

/// Sólo llevamos la vista a la fila activa cuando la selección cambió de
/// verdad. Hacerlo en cada cuadro hace que la rueda/trackpad vuelva siempre a
/// la fila seleccionada.
fn scroll_to_selection_once(ctx: &egui::Context, key: Id, sel: usize) -> bool {
    let last: Option<usize> = ctx.data(|d| d.get_temp(key));
    if last == Some(sel) {
        return false;
    }
    ctx.data_mut(|d| d.insert_temp(key, sel));
    true
}

/// Llamado al final de `overlays::show`: dibuja el selector activo si es uno
/// de los tres chips.
pub fn pickers(app: &mut App, ctx: &egui::Context) {
    drain_checkouts(app, ctx);
    if app.overlay == Overlay::None {
        // Un selector abierto con ⌘P o un atajo no hereda el modo del anterior.
        set_picker_context(ctx, false, None);
    }
    // Velo sobre el panel enfocado, por debajo de la capa Foreground de los
    // selectores. El clic fuera lo cierra `outside_click` (con su guardia de
    // cuadros para no cerrar en el mismo clic que abrió el popup).
    if matches!(
        &app.overlay,
        Overlay::NodePicker { .. } | Overlay::DirPicker { .. } | Overlay::BranchPicker { .. }
    ) {
        let _ = crate::overlays::picker_backdrop(app, ctx);
    }
    match app.overlay.clone() {
        Overlay::NodePicker { .. } => node_picker(app, ctx),
        Overlay::DirPicker { .. } => dir_picker(app, ctx),
        Overlay::BranchPicker { .. } => branch_picker(app, ctx),
        _ => {}
    }
}

fn node_picker(app: &mut App, ctx: &egui::Context) {
    let Overlay::NodePicker { items, selected, anchor, active } = app.overlay.clone() else { return };
    let th = app.theme.clone();
    let running = picker_running(ctx);
    let note = running.then_some("Se abrirá en una pestaña nueva");
    let (area, w, h, _) = popup(
        app, ctx, PickerKind::Node, "node_picker", anchor, 300.0, items.len(), "Node", note,
    );
    let row_h = widgets::float_row_h(ctx, app);
    let mut sel = selected;
    // El marker de versión puede llegar justo después de abrir (shell aún
    // arrancando). Se adopta una sola vez si al abrir no se conocía.
    let mut active = active;
    if active.is_empty() {
        if let Some(cur) = app.focused_pane().map(|p| p.node_version.clone()) {
            if items.iter().any(|v| version_eq(v, &cur)) {
                active = cur;
                sel = items.iter().position(|v| version_eq(v, &active)).unwrap_or(sel);
            }
        }
    }
    // El filtro del prompt se conserva en memoria temporal mientras el
    // popup sigue abierto (se reinicia al reabrirlo, como Telescope).
    let filter_id = Id::new(("node_filter", app.picker_opened_frame));
    let mut q: String = ctx.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let visible: Vec<&String> = items
        .iter()
        .filter(|v| q.is_empty() || v.to_lowercase().contains(&q.to_lowercase()))
        .collect();
    let nav = crate::listnav::read(ctx, q.is_empty());
    if nav.step.is_some() {
        crate::listnav::disarm_hover(ctx);
    }
    sel = nav.apply(sel, visible.len(), crate::listnav::page_rows(ctx));
    let (enter, esc) = (nav.choose, nav.esc);
    let scroll_key = Id::new(("picker_scrolled", "node", app.picker_opened_frame));
    let scroll_sel = scroll_to_selection_once(ctx, scroll_key, sel);
    let mut pick: Option<String> = None;
    let mut rect = None;
    let a: &App = app;
    area.show(ctx, |ui| {
        let (outer, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let count = format!("{}/{}", if visible.is_empty() { 0 } else { sel + 1 }, visible.len());
        let boxes = picker_boxes(
            ui, a, outer, "Node", Some(&count), visible.len(), false, note,
        );
        picker_prompt(a, ui, boxes.prompt, &mut q, "Filtrar versiones…", Id::new("node_picker_search"));
        ui.scope_builder(UiBuilder::new().max_rect(boxes.results), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            thin_scrollbar(ui);
            let p = ui.painter().with_clip_rect(boxes.results);
            egui::ScrollArea::vertical()
                .id_salt("node_rows")
                .max_height(boxes.results.height())
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if visible.is_empty() {
                        ui.painter().text(
                            boxes.results.center(),
                            Align2::CENTER_CENTER,
                            "No hay versiones que coincidan",
                            a.ui_font(0.0),
                            th.muted(),
                        );
                    }
                    for (i, v) in visible.iter().enumerate() {
                        let r = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                        let (rr, resp) = row(ui, a, r, i == sel);
                        if i == sel && scroll_sel {
                            ui.scroll_to_rect(rr, None);
                        }
                        let is_active = version_eq(v, &active);
                        row_icon(&p, a, rr.center().y, rr.left(), RowIcon::Version, is_active);
                        let resp = if paint_row_text(&p, a, rr, v, &q, th.foreground) {
                            resp.tip(v.as_str())
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            pick = Some((*v).clone());
                        }
                    }
                });
        });
        rect = Some(boxes.shell);
    });
    // El panel exterior ya incluye su padding: un clic en él no cierra el popup.
    app.picker_rect = rect;
    ctx.data_mut(|d| d.insert_temp(filter_id, q.clone()));
    if let Overlay::NodePicker { selected: s, active: aa, .. } = &mut app.overlay {
        *s = sel;
        *aa = active;
    }
    if esc || outside_click(app, ctx) {
        close(app);
    } else if let Some(v) = pick {
        apply_node_pick(app, ctx, v);
    } else if enter {
        if let Some(v) = visible.get(sel).map(|v| (*v).clone()) {
            apply_node_pick(app, ctx, v);
        }
    }
}

fn dir_picker(app: &mut App, ctx: &egui::Context) {
    let cwd = app.focused_pane().map(|p| p.cwd.clone()).unwrap_or_default();
    let Overlay::DirPicker { query, selected, anchor } = app.overlay.clone() else { return };
    let th = app.theme.clone();
    let running = picker_running(ctx);
    let note = running.then_some("Se abrirá en una pestaña nueva");
    // `browse_dir` vive en los datos temporales del contexto: el `Overlay` no
    // cambia de forma, pero el estado se reinicia cada vez que se abre el popup.
    let nav_id = dir_browse_id(app);
    let stored: Option<PathBuf> = ctx.data(|d| d.get_temp(nav_id));
    let browse_dir = stored.clone().unwrap_or_else(|| cwd.clone());
    let entries = list_dir_entries(&browse_dir, &query);
    let rows = entries.len() + 2; // "✓ Ir a esta carpeta" y ".."
    let (area, w, h, show_preview) = popup(
        app, ctx, PickerKind::Dir, "dir_picker", anchor, 640.0, rows, "Directorios", note,
    );
    let row_h = widgets::float_row_h(ctx, app);
    let k = dir_keys(ctx, query.is_empty());
    let mut sel = if stored.is_none() {
        if entries.is_empty() { 0 } else { 2 }
    } else {
        selected.min(rows.saturating_sub(1))
    };
    if let Some(step) = k.step {
        crate::listnav::disarm_hover(ctx);
        sel = crate::listnav::step_selection(sel, rows, step, crate::listnav::page_rows(ctx));
    }
    let key_action = if k.enter {
        Some(DirNav::Go(browse_dir.clone()))
    } else if k.go || k.right {
        Some(dir_enter_action(&browse_dir, &entries, sel, k.go))
    } else if k.left || k.back {
        Some(DirNav::Up(nav_parent(&browse_dir)))
    } else {
        None
    };
    let scroll_key = Id::new((
        "picker_scrolled", "dir", app.picker_opened_frame, browse_dir.clone(), query.clone(),
    ));
    let scroll_sel = scroll_to_selection_once(ctx, scroll_key, sel);
    // Con todas las filas visibles, el pie muestra la ayuda de navegación.
    let help = [
        "↑↓ mover · ↵/⇥ elegir · → entrar · ← subir",
        "↑↓ · ↵/⇥ elegir · → entrar · ← subir",
        "↑↓ mover · ↵/⇥ elegir · esc cerrar",
    ];
    let mut q = query.clone();
    let mut click_action: Option<DirNav> = None;
    let mut clicked_row: Option<usize> = None;
    let mut rect = None;
    let a: &App = app;
    area.show(ctx, |ui| {
        let (outer, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        // Conteo sobre entradas reales: las filas "Ir aquí" y ".." cuentan 0.
        let idx = match dir_row_at(sel, &entries) {
            Some(DirRow::Entry(i)) => i + 1,
            _ => 0,
        };
        let count = format!("{idx}/{}", entries.len());
        // El título de la cabecera es la ruta navegada, con `~` y recorte por
        // la izquierda para que nunca invada el contador ni la nota.
        let prefix = "Directorios · ";
        let path_label = short_dir_path(&browse_dir);
        let label_font = a.ui_font(-1.0);
        let measure = |text: &str| {
            ui.painter().layout_no_wrap(text.to_string(), label_font.clone(), th.muted()).size().x
        };
        let prefix_w = measure(prefix);
        let inner_w = outer.width() - 2.0 * widgets::FLOAT_PAD - 2.0 * widgets::FLOAT_INNER_PAD_X;
        let right_w = widgets::float_header_labels_w(
            ui.painter(), &label_font, Some(&count), note,
        );
        let title_max = widgets::float_header_title_max(inner_w, right_w);
        let short = widgets::truncate_left(
            ui.painter(), &path_label, label_font, th.muted(), (title_max - prefix_w).max(0.0),
        );
        let title = format!("{prefix}{short}");
        let boxes = picker_boxes_impl(
            ui, a, outer, &title, Some(&count), rows, show_preview, note, &help,
        );
        picker_prompt(a, ui, boxes.prompt, &mut q, "Buscar directorios…", Id::new("dir_picker_search"));
        ui.scope_builder(UiBuilder::new().max_rect(boxes.scope), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            thin_scrollbar(ui);
            let p = ui.painter().with_clip_rect(boxes.results);
            egui::ScrollArea::vertical()
                .id_salt("dir_rows")
                .max_height(boxes.results.height())
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut draw = |i: usize, label: &str, needle: &str, kind: RowIcon, is_dir: bool| {
                        let r = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                        let (rr, resp) = row(ui, a, r, i == sel);
                        if i == sel && scroll_sel {
                            ui.scroll_to_rect(rr, None);
                        }
                        row_icon(&p, a, rr.center().y, rr.left(), kind, false);
                        let color = if i == sel || is_dir { th.foreground } else { th.muted() };
                        let resp = if paint_row_text(&p, a, rr, label, needle, color) {
                            resp.tip(label.to_string())
                        } else {
                            resp
                        };
                        let dbl = resp.double_clicked();
                        if resp.clicked() || dbl {
                            clicked_row = Some(i);
                            click_action = dir_click_action(&browse_dir, &entries, i, dbl);
                        }
                    };
                    draw(0, "Ir a esta carpeta", "", RowIcon::Check, true);
                    draw(1, ".. (Directorio superior)", "", RowIcon::Up, true);
                    for (i, e) in entries.iter().enumerate() {
                        let icon = if e.is_dir { RowIcon::Folder } else { RowIcon::File };
                        draw(i + 2, &e.name, &q, icon, e.is_dir);
                    }
                });
        });
        // Vista previa del seleccionado (sólo si el panel permite la caja).
        if let Some(prev) = boxes.preview {
            let preview_target = match dir_row_at(sel, &entries) {
                Some(DirRow::GoHere) | None => Some((browse_dir.clone(), true)),
                Some(DirRow::Parent) => Some((nav_parent(&browse_dir), true)),
                Some(DirRow::Entry(i)) => entries.get(i).map(|e| (e.path.clone(), e.is_dir)),
            };
            let items = preview_target
                .as_ref()
                .map(|(p, d)| preview_items(p, *d))
                .unwrap_or_default();
            let p = ui.painter().with_clip_rect(prev);
            if items.len() == 1 && items[0].text == "(carpeta vacía)" {
                p.text(prev.center(), Align2::CENTER_CENTER, "(carpeta vacía)", a.ui_font(-1.0), th.faint());
            } else {
                // Primera fila alineada con la de Resultados: misma altura de fila.
                let mut y = prev.top() + row_h / 2.0;
                for item in items.iter() {
                    if y + row_h / 2.0 > prev.bottom() {
                        break;
                    }
                    let max = (prev.width() - TEXT_X - 8.0).max(0.0);
                    let label = widgets::truncate_right(
                        &p, &item.text, a.ui_font(-1.0), th.muted(), max,
                    );
                    if label != item.text {
                        let line = Rect::from_min_max(
                            Pos2::new(prev.left(), y - row_h / 2.0),
                            Pos2::new(prev.right(), y + row_h / 2.0),
                        );
                        ui.allocate_rect(line, Sense::hover()).tip(item.text.clone());
                    }
                    if let Some(is_dir) = item.icon {
                        let icon = Rect::from_center_size(
                            Pos2::new(prev.left() + ICON_CX, y),
                            vec2(widgets::FLOAT_ICON_W, widgets::FLOAT_ICON_W),
                        );
                        if is_dir { icons::folder(&p, icon, th.accent); } else { icons::file(&p, icon, th.muted()); }
                    }
                    p.text(
                        Pos2::new(prev.left() + TEXT_X, y), Align2::LEFT_CENTER,
                        label, a.ui_font(-1.0), th.muted(),
                    );
                    y += row_h;
                }
            }
        }
        rect = Some(boxes.shell);
    });
    // El panel exterior ya incluye su padding: un clic en él no cierra el popup.
    app.picker_rect = rect;
    let query_changed = q != query;
    let nav = key_action.or(click_action);
    let mut next_browse: Option<PathBuf> = None;
    let mut go_path: Option<PathBuf> = None;
    let mut pick_path: Option<PathBuf> = None;
    match nav {
        Some(DirNav::Browse(dir)) | Some(DirNav::Up(dir)) => next_browse = Some(dir),
        Some(DirNav::Go(path)) => go_path = Some(path),
        Some(DirNav::Pick(path)) => pick_path = Some(path),
        None => {}
    }
    if let Overlay::DirPicker { query: qq, selected: s, .. } = &mut app.overlay {
        if let Some(dir) = &next_browse {
            *qq = String::new();
            *s = if list_dir_entries(dir, "").is_empty() { 0 } else { 2 };
        } else {
            *qq = q.clone();
            if query_changed {
                *s = if list_dir_entries(&browse_dir, &q).is_empty() { 0 } else { 2 };
            } else {
                *s = clicked_row.unwrap_or(sel);
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(nav_id, next_browse.clone().unwrap_or(browse_dir)));
    if k.esc || outside_click(app, ctx) {
        close(app);
    } else if let Some((path, is_dir)) = go_path.map(|p| (p, true))
        .or_else(|| pick_path.map(|p| (p, false)))
    {
        apply_dir_pick(app, ctx, path.to_string_lossy().to_string(), is_dir);
    }
}

fn branch_picker(app: &mut App, ctx: &egui::Context) {
    let cwd = app.focused_pane().map(|p| p.cwd.clone()).unwrap_or_default();
    let Overlay::BranchPicker { query, selected, anchor, current } = app.overlay.clone() else { return };
    let th = app.theme.clone();
    let running = picker_running(ctx);
    let note = running.then_some("Se cambiará sin interrumpir el programa");
    let all = {
        let c = ctx.clone();
        crate::git::branches_cached(&cwd, move || c.request_repaint())
    };
    let q = query.to_lowercase();
    let items: Vec<String> = all.into_iter().filter(|b| b.to_lowercase().contains(&q)).collect();
    let (area, w, h, _) = popup(
        app, ctx, PickerKind::Branch, "branch_picker", anchor, 320.0, items.len(), "Ramas", note,
    );
    let row_h = widgets::float_row_h(ctx, app);
    let mut sel = selected;
    let mut current = current;
    if current.is_empty() {
        if let Some(cur) = app.focused_pane().map(|p| p.git_branch.clone()) {
            if items.iter().any(|b| name_eq(b, &cur)) {
                current = cur;
                sel = items.iter().position(|b| name_eq(b, &current)).unwrap_or(sel);
            }
        }
    }
    let nav = crate::listnav::read(ctx, query.is_empty());
    if nav.step.is_some() {
        crate::listnav::disarm_hover(ctx);
    }
    sel = nav.apply(sel, items.len(), crate::listnav::page_rows(ctx));
    let (enter, esc) = (nav.choose, nav.esc);
    let scroll_key = Id::new(("picker_scrolled", "branch", app.picker_opened_frame, query.clone()));
    let scroll_sel = scroll_to_selection_once(ctx, scroll_key, sel);
    let mut text = query.clone();
    let mut pick: Option<String> = None;
    let mut rect = None;
    let a: &App = app;
    area.show(ctx, |ui| {
        let (outer, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        // Sin repositorio git no hay nada que contar: se oculta «0/0».
        let count = (!items.is_empty()).then(|| format!("{}/{}", sel + 1, items.len()));
        let boxes = picker_boxes(
            ui, a, outer, "Ramas", count.as_deref(), items.len(), false, note,
        );
        picker_prompt(a, ui, boxes.prompt, &mut text, "Buscar ramas…", Id::new("branch_picker_search"));
        ui.scope_builder(UiBuilder::new().max_rect(boxes.results), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            thin_scrollbar(ui);
            let p = ui.painter().with_clip_rect(boxes.results);
            egui::ScrollArea::vertical()
                .id_salt("branch_rows")
                .max_height(boxes.results.height())
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.painter().text(
                            boxes.results.center(),
                            Align2::CENTER_CENTER,
                            "No es un repositorio git",
                            a.ui_font(0.0),
                            th.muted(),
                        );
                    }
                    for (i, b) in items.iter().enumerate() {
                        let r = Rect::from_min_size(ui.cursor().min, vec2(boxes.results.width(), row_h));
                        let (rr, resp) = row(ui, a, r, i == sel);
                        if i == sel && scroll_sel {
                            ui.scroll_to_rect(rr, None);
                        }
                        let active = name_eq(b, &current);
                        row_icon(&p, a, rr.center().y, rr.left(), RowIcon::Branch, active);
                        let resp = if paint_row_text(&p, a, rr, b, &q, th.foreground) {
                            resp.tip(b.clone())
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            pick = Some(b.clone());
                        }
                    }
                });
        });
        rect = Some(boxes.shell);
    });
    // El panel exterior ya incluye su padding: un clic en él no cierra el popup.
    app.picker_rect = rect;
    if text != query {
        if let Overlay::BranchPicker { query: qq, selected: s, .. } = &mut app.overlay {
            *qq = text;
            *s = 0;
        }
    } else if let Overlay::BranchPicker { selected: s, current: c, .. } = &mut app.overlay {
        *s = sel;
        *c = current;
    }
    let chosen = pick.or_else(|| if enter { items.get(sel).cloned() } else { None });
    if esc || outside_click(app, ctx) {
        close(app);
    } else if let Some(b) = chosen {
        apply_branch_pick(app, ctx, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_semver_desc() {
        let mut v = vec!["v22.14.0".to_string(), "v26.13.0".into(), "v24.22.2".into()];
        sort_versions(&mut v);
        assert_eq!(v, vec!["v26.13.0", "v24.22.2", "v22.14.0"]);
    }

    #[test]
    fn version_equivalence_ignores_v_prefix_and_spaces() {
        assert!(version_eq("v22.14.0", "22.14.0"));
        assert!(version_eq(" 22.14.0 ", "v22.14.0"));
        assert!(!version_eq("v22.14.0", "v22.14.1"));
        assert!(!version_eq("", ""));
    }

    #[test]
    fn branch_equivalence_ignores_spaces() {
        assert!(name_eq(" main ", "main"));
        assert!(!name_eq("main", "main2"));
    }

    #[test]
    fn directory_entries_sorted_dirs_first_and_filtered() {
        let e = |name: &str, dir: bool| DirEntry { name: name.into(), path: PathBuf::from(name), is_dir: dir };
        let out = filter_entries(
            [e("z.txt", false), e("B", true), e("a.txt", false), e(".oculto", false), e("A.txt", false)],
            "",
        );
        assert_eq!(
            out.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["B", "A.txt", "a.txt", "z.txt"]
        );
        let hidden = filter_entries(
            [e(".env", false), e("A.txt", false), e(".config", true)],
            ".",
        );
        assert_eq!(
            hidden.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec![".config", ".env", "A.txt"]
        );
    }

    #[test]
    fn chip_path_truncates_after_three_components() {
        assert_eq!(short_chip_path("~/Desktop/terminal-studio"), "~/Desktop/terminal-studio");
        assert_eq!(short_chip_path("~/Proyectos/backend/acme-phones"), "…/backend/acme-phones");
        // Las rutas de Windows usan '\\' y también deben acortarse.
        assert_eq!(short_chip_path("C:\\Users\\me\\proyectos\\frontend"), "…/proyectos/frontend");
    }

    #[test]
    fn navegacion_entra_y_sube_sin_salir_de_la_raiz() {
        let root = Path::new("/");
        assert_eq!(nav_parent(root), root);
        // Construir los esperados con `join` evita mezclar '/' y '\\' en Windows.
        let a = Path::new("/a");
        let ab = a.join("b");
        assert_eq!(nav_parent(&ab), a.to_path_buf());
        assert_eq!(nav_enter(a, "hijos"), a.join("hijos"));
    }

    #[test]
    fn accion_de_enter_segun_tipo_de_entrada_y_modificador() {
        let browse = PathBuf::from("/a");
        let dir = DirEntry { name: "proyectos".into(), path: PathBuf::from("/a/proyectos"), is_dir: true };
        let file = DirEntry { name: "notas.txt".into(), path: PathBuf::from("/a/notas.txt"), is_dir: false };
        let entries = [dir.clone(), file.clone()];
        // Fila "Ir aquí" (0) y ".." (1).
        assert_eq!(dir_enter_action(&browse, &entries, 0, false), DirNav::Go(browse.clone()));
        assert_eq!(dir_enter_action(&browse, &entries, 1, false), DirNav::Up(PathBuf::from("/")));
        // Enter sobre carpeta entra en el popup; sobre archivo lo elige.
        assert_eq!(dir_enter_action(&browse, &entries, 2, false), DirNav::Browse(dir.path.clone()));
        assert_eq!(dir_enter_action(&browse, &entries, 3, false), DirNav::Pick(file.path.clone()));
        // ⌘Enter va a la carpeta seleccionada, o a browse_dir si es archivo.
        assert_eq!(dir_enter_action(&browse, &entries, 2, true), DirNav::Go(dir.path.clone()));
        assert_eq!(dir_enter_action(&browse, &entries, 3, true), DirNav::Go(browse.clone()));
        assert_eq!(dir_enter_action(&browse, &entries, 0, true), DirNav::Go(browse.clone()));
        assert_eq!(dir_row_at(4, &entries), None);
    }

    #[test]
    fn clic_simple_selecciona_y_doble_clic_entra() {
        let browse = PathBuf::from("/a");
        let dir = DirEntry { name: "proyectos".into(), path: PathBuf::from("/a/proyectos"), is_dir: true };
        let file = DirEntry { name: "notas.txt".into(), path: PathBuf::from("/a/notas.txt"), is_dir: false };
        let entries = [dir.clone(), file.clone()];
        // «Ir a esta carpeta» responde a un solo clic.
        assert_eq!(dir_click_action(&browse, &entries, 0, false), Some(DirNav::Go(browse.clone())));
        // El resto sólo se selecciona con un clic.
        for i in 1..=3 {
            assert_eq!(dir_click_action(&browse, &entries, i, false), None);
        }
        // Doble clic: sube, entra en la carpeta o elige el archivo.
        assert_eq!(dir_click_action(&browse, &entries, 1, true), Some(DirNav::Up(PathBuf::from("/"))));
        assert_eq!(dir_click_action(&browse, &entries, 2, true), Some(DirNav::Browse(dir.path.clone())));
        assert_eq!(dir_click_action(&browse, &entries, 3, true), Some(DirNav::Pick(file.path.clone())));
    }

    #[test]
    fn ruta_del_titulo_acorta_la_casa() {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        assert_eq!(short_dir_path(&home), "~");
        assert_eq!(short_dir_path(&home.join("proyectos").join("Frontend")), "~/proyectos/Frontend");
        // Fuera de la casa, separador consistente aunque la ruta traiga '\\'.
        assert_eq!(short_dir_path(Path::new("C:\\Users\\otro\\proyectos")), "C:/Users/otro/proyectos");
    }

    #[test]
    fn single_quote_escaping() {
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
