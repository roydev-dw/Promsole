//! Cuadro de confirmación del control remoto: muestra el primer pedido de
//! `App::approvals` y deja permitirlo, rechazarlo o permitir toda la cola.
//! Es modal: tapa la ventana, bloquea clics y teclado y queda por encima de
//! cualquier otro overlay.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::text::{LayoutJob, TextFormat};
use egui::scroll_area::ScrollBarVisibility;
use egui::style::ScrollStyle;
use egui::{Align2, Color32, Event, FontId, Galley, Id, Key, LayerId, Order, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, vec2};

use crate::app::{App, short_path};
use crate::control::approval::Summary;
use crate::theme;
use crate::widgets;

/// Teclas del cuadro tomadas al empezar el cuadro (ver `capture_keys`).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Keys {
    enter: bool,
    esc: bool,
    /// Movimiento neto del foco entre botones: -1 izquierda, +1 derecha.
    step: i32,
}

fn keys_id() -> Id {
    Id::new("approval_keys")
}

/// Tiempo mínimo que el pedido (y la cantidad de "Permitir los N") tiene
/// que estar a la vista, con la ventana enfocada, antes de que Enter o un
/// clic en Permitir cuenten. Evita aprobar algo que el usuario no llegó a
/// ver: un Enter que ya venía tecleado para el terminal, una tecla mantenida,
/// un doble clic o un Enter apenas vuelve a la ventana con Cmd+Tab.
const ARM_DELAY: Duration = Duration::from_millis(450);

/// Qué mostraba el cuadro y desde cuándo (se guarda entre cuadros).
#[derive(Clone, Copy, Debug)]
struct Shown {
    /// `Pending::seq` del pedido al frente.
    seq: u64,
    /// Primera vez que se dibujó ese pedido.
    since: Instant,
    /// Largo de la cola dibujado y desde cuándo se ve ese número.
    len: usize,
    len_since: Instant,
    /// Si la ventana tenía el foco en ese dibujo.
    focused: bool,
}

fn shown_id() -> Id {
    Id::new("approval_shown")
}

/// Estado del cuadro para este dibujo, a partir del anterior. Si cambió el
/// pedido del frente (o la cantidad en cola) el reloj vuelve a empezar. Sin
/// foco también: la app sigue repintando en segundo plano, pero el usuario no
/// ve el cuadro, así que solo cuenta el tiempo a la vista con foco (y al
/// volver a la ventana la espera empieza de nuevo).
fn next_shown(prev: Option<Shown>, seq: u64, len: usize, now: Instant, focused: bool) -> Shown {
    match prev {
        Some(p) if p.seq == seq && p.focused && focused => Shown {
            seq,
            since: p.since,
            len,
            len_since: if p.len == len { p.len_since } else { now },
            focused,
        },
        _ => Shown { seq, since: now, len, len_since: now, focused },
    }
}

/// `(permitir, permitir los N)`: si ya pasó `ARM_DELAY` desde que se ven.
fn armed(s: &Shown, now: Instant) -> (bool, bool) {
    let allow = now.saturating_duration_since(s.since) >= ARM_DELAY;
    let all = allow && now.saturating_duration_since(s.len_since) >= ARM_DELAY;
    (allow, all)
}

/// Decisión del cuadro. Rechazar (clic o Esc) es inmediato; Permitir y
/// Permitir los N solo cuentan con el cuadro ya armado.
fn decide(
    clicked: Option<Choice>,
    keys: Keys,
    focus: Choice,
    allow_armed: bool,
    all_armed: bool,
) -> Option<Choice> {
    match clicked {
        Some(Choice::Reject) => return Some(Choice::Reject),
        Some(Choice::Allow) if allow_armed => return Some(Choice::Allow),
        Some(Choice::AllowAll) if all_armed => return Some(Choice::AllowAll),
        _ => {}
    }
    if keys.esc {
        Some(Choice::Reject)
    } else if keys.enter {
        // Enter acepta el botón enfocado (por defecto, Permitir), con las
        // mismas esperas que el clic.
        match focus {
            Choice::Reject => Some(Choice::Reject),
            Choice::Allow if allow_armed => Some(Choice::Allow),
            Choice::AllowAll if all_armed => Some(Choice::AllowAll),
            _ => None,
        }
    } else {
        None
    }
}

/// Mueve el foco entre los botones (en el orden en que se dibujan, de izquierda
/// a derecha) con ciclo. Si `cur` no está entre ellos, vuelve a `fallback`.
fn move_focus(order: &[Choice], cur: Choice, step: i32, fallback: Choice) -> Choice {
    let Some(pos) = order.iter().position(|c| *c == cur) else { return fallback };
    let n = order.len() as i32;
    order[(pos as i32 + step).rem_euclid(n) as usize]
}

/// Foco guardado entre cuadros: `(seq del pedido, botón)`.
fn focus_id() -> Id {
    Id::new("approval_focus")
}

/// Líneas del comando (`\n`), contando una última vacía si termina en `\n`.
fn line_count(command: &str) -> usize {
    if command.is_empty() { 0 } else { command.split('\n').count() }
}

/// El comando por partes `(texto, es_marca)`: los tabs se ven como `⇥` y las
/// tiradas de 4 espacios o más como `␣×N`, para que nada quede escondido en
/// un hueco en blanco.
fn command_segments(command: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut push = |text: String, mark: bool| match out.last_mut() {
        Some((t, m)) if *m == mark && !mark => t.push_str(&text),
        _ => out.push((text, mark)),
    };
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' => {
                let mut n = 1;
                while chars.peek() == Some(&' ') {
                    chars.next();
                    n += 1;
                }
                if n >= 4 {
                    push(format!("␣×{n}"), true);
                } else {
                    push(" ".repeat(n), false);
                }
            }
            '\t' => push("⇥".to_string(), true),
            c => push(c.to_string(), false),
        }
    }
    out
}

/// Filas del comando que quedan (aunque sea en parte) por debajo de lo visible.
fn hidden_rows_below(row_bottoms: impl IntoIterator<Item = f32>, offset: f32, view_h: f32) -> usize {
    row_bottoms.into_iter().filter(|b| *b > offset + view_h + 0.5).count()
}

fn more_rows_label(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("↓ 1 línea más".to_string()),
        n => Some(format!("↓ {n} líneas más")),
    }
}

/// Separación entre el título del pedido y la línea de la carpeta.
const LINE_GAP: f32 = 4.0;
/// Separación entre la carpeta y el bloque del comando.
const BLOCK_GAP: f32 = 12.0;
/// Separación entre el bloque del comando y la fila de botones.
const BUTTONS_GAP: f32 = 14.0;
/// Padding interior del bloque del comando.
const BLOCK_PAD_X: f32 = 12.0;
const BLOCK_PAD_Y: f32 = 9.0;
/// Hueco entre el `$` del bloque y el comando.
const PROMPT_GAP: f32 = 8.0;
/// Botones: padding y separación.
const BTN_PAD_X: f32 = 12.0;
const BTN_PAD_Y: f32 = 6.0;
const BTN_GAP: f32 = 8.0;
const BTN_KEY_GAP: f32 = 8.0;

/// Debe llamarse al principio de `App::ui`, antes de los atajos y de los
/// paneles: con un pedido en espera, Enter y Esc son del cuadro y el resto del
/// teclado no llega a la línea de comandos ni al proceso que esté corriendo.
pub fn capture_keys(app: &App, ctx: &egui::Context) {
    if app.approvals.is_empty() {
        return;
    }
    let keys = ctx.input_mut(|i| {
        let mut k = Keys::default();
        for e in &i.events {
            // Las repeticiones (tecla mantenida) no cuentan.
            if let Event::Key { key, pressed: true, repeat: false, modifiers, .. } = e {
                if modifiers.is_none() {
                    match key {
                        Key::Enter => k.enter = true,
                        Key::Escape => k.esc = true,
                        Key::ArrowLeft | Key::ArrowUp => k.step -= 1,
                        Key::ArrowRight | Key::ArrowDown | Key::Tab => k.step += 1,
                        _ => {}
                    }
                } else if *key == Key::Tab && modifiers.shift && !modifiers.command && !modifiers.ctrl && !modifiers.alt {
                    k.step -= 1;
                }
            }
        }
        // Todo el teclado es del cuadro, aunque todavía no esté armado.
        i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_)));
        k
    });
    ctx.data_mut(|d| d.insert_temp(keys_id(), keys));
}

/// Texto de la primera línea, por partes: `(texto, es_comando)`.
fn heading_parts(s: &Summary) -> Vec<(String, bool)> {
    if s.command.is_empty() {
        return vec![(s.action.clone(), false)];
    }
    if s.action == "Ejecutar" {
        let n = line_count(&s.command);
        let text = if n > 1 { format!("{} ({n} líneas)", s.action) } else { s.action.clone() };
        return vec![(text, false)];
    }
    let running: String = command_segments(&s.command)
        .into_iter()
        .map(|(t, _)| t)
        .collect::<String>()
        .replace('\n', " ↵ ");
    vec![
        (format!("{} (está corriendo ", s.action), false),
        (running, true),
        (")".to_string(), false),
    ]
}

/// Nota del borde superior: solo con más de un pedido en la cola.
fn counter_label(len: usize) -> Option<String> {
    (len > 1).then(|| format!("1 de {len}"))
}

/// Tercer botón: solo con más de un pedido en la cola.
fn allow_all_label(len: usize) -> Option<String> {
    (len > 1).then(|| format!("Permitir los {len}"))
}

fn fmt(font: &FontId, color: Color32) -> TextFormat {
    TextFormat { font_id: font.clone(), color, ..Default::default() }
}

fn wrapped(ctx: &egui::Context, mut job: LayoutJob, width: f32) -> Arc<Galley> {
    job.wrap.max_width = width.max(40.0);
    ctx.fonts_mut(|f| f.layout_job(job))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Allow,
    Reject,
    AllowAll,
}

/// Botón del cuadro: etiqueta y, a la derecha, la tecla en tono apagado.
struct Button {
    label: String,
    key: Option<&'static str>,
    choice: Choice,
    primary: bool,
}

fn button_width(ctx: &egui::Context, b: &Button, font: &FontId, key_font: &FontId) -> f32 {
    let w = |t: &str, f: &FontId| ctx.fonts_mut(|fs| fs.layout_no_wrap(t.to_string(), f.clone(), Color32::WHITE).size().x);
    let key_w = b.key.map_or(0.0, |k| BTN_KEY_GAP + w(k, key_font));
    w(&b.label, font) + key_w + 2.0 * BTN_PAD_X
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let keys: Keys = ctx.data_mut(|d| d.remove_temp(keys_id())).unwrap_or_default();
    let Some(current) = app.approvals.current() else { return };
    let summary = current.summary.clone();
    let seq = current.seq;
    let len = app.approvals.len();
    let now = Instant::now();
    let prev_shown = ctx.data(|d| d.get_temp::<Shown>(shown_id()));
    let focused = ctx.input(|i| i.focused);
    let shown = next_shown(prev_shown, seq, len, now, focused);
    let (allow_armed, all_armed) = armed(&shown, now);
    let th = app.theme.clone();
    let screen = ctx.content_rect();

    let width = 560.0_f32.min(screen.width() - 24.0);
    let pad = widgets::FLOAT_PAD;
    let content_w = width - 2.0 * pad;
    let bold = app.ui_bold(0.0);
    let body = app.ui_font(0.0);
    let small = app.ui_font(-1.0);
    let mono = app.font();

    // Primera línea: qué se va a hacer.
    let mut job = LayoutJob::default();
    for (text, is_cmd) in heading_parts(&summary) {
        let (font, color) = if is_cmd { (&body, th.accent) } else { (&bold, th.foreground) };
        job.append(&text, 0.0, fmt(font, color));
    }
    let heading = wrapped(ctx, job, content_w);

    // Dónde: la carpeta, acortada con `~`.
    let mut job = LayoutJob::default();
    job.append("en ", 0.0, fmt(&body, th.muted()));
    job.append(&short_path(&summary.cwd), 0.0, fmt(&body, th.foreground));
    let folder = wrapped(ctx, job, content_w);

    // Pestaña y workspace, en tono apagado.
    let target = summary.target.as_ref().map(|t| {
        let mut job = LayoutJob::default();
        job.append(t, 0.0, fmt(&body, th.muted()));
        wrapped(ctx, job, content_w)
    });
    let target_h = target.as_ref().map_or(0.0, |g| LINE_GAP + g.size().y);

    // El comando completo, sin recortar: se ajusta en varias líneas. Abrir
    // una pestaña sin `--run` no tiene bloque.
    let has_block = !summary.command.is_empty();
    let prompt_w = ctx.fonts_mut(|f| f.layout_no_wrap("$".into(), mono.clone(), Color32::WHITE).size().x);
    let cmd_w = content_w - 2.0 * BLOCK_PAD_X - prompt_w - PROMPT_GAP;
    let mark_fmt = TextFormat {
        background: theme::mix(th.background, th.accent, 0.18),
        ..fmt(&mono, th.accent)
    };
    let segments = command_segments(&summary.command);
    let layout_cmd = |w: f32| {
        let mut job = LayoutJob::default();
        for (text, mark) in &segments {
            let f = if *mark { mark_fmt.clone() } else { fmt(&mono, th.foreground) };
            job.append(text, 0.0, f);
        }
        wrapped(ctx, job, w)
    };
    let mut command = layout_cmd(cmd_w);
    // Un comando enorme no debe sacar los botones de la pantalla: el bloque
    // tiene tope y, si se pasa, se desplaza con la barra siempre visible y
    // una marca de cuántas líneas quedan abajo.
    let max_cmd_h = (screen.height() * 0.4).max(command.rows.first().map_or(20.0, |r| r.height()));
    let scroll_style = ScrollStyle::solid();
    let overflow = command.size().y > max_cmd_h + 0.5;
    if overflow {
        command = layout_cmd(cmd_w - scroll_style.allocated_width());
    }
    let cmd_view_h = command.size().y.min(max_cmd_h);
    let block_h = if has_block { cmd_view_h + 2.0 * BLOCK_PAD_Y } else { 0.0 };
    let more_h = if overflow {
        LINE_GAP + ctx.fonts_mut(|f| f.layout_no_wrap("M".into(), small.clone(), Color32::WHITE).size().y)
    } else {
        0.0
    };

    let mut buttons = Vec::new();
    if let Some(label) = allow_all_label(len) {
        buttons.push(Button { label, key: None, choice: Choice::AllowAll, primary: false });
    }
    buttons.push(Button { label: "Rechazar".into(), key: Some("Esc"), choice: Choice::Reject, primary: false });
    buttons.push(Button { label: "Permitir".into(), key: Some("Enter"), choice: Choice::Allow, primary: true });
    let order: Vec<Choice> = buttons.iter().map(|b| b.choice).collect();
    let mut focus = match ctx.data(|d| d.get_temp::<(u64, Choice)>(focus_id())) {
        Some((s, c)) if s == seq => c,
        _ => Choice::Allow,
    };
    if keys.step != 0 {
        focus = move_focus(&order, focus, keys.step.signum(), Choice::Allow);
    } else if !order.contains(&focus) {
        focus = Choice::Allow;
    }
    ctx.data_mut(|d| d.insert_temp(focus_id(), (seq, focus)));
    let btn_h = ctx.fonts_mut(|f| f.layout_no_wrap("M".into(), body.clone(), Color32::WHITE).size().y) + 2.0 * BTN_PAD_Y;

    let block_total = if has_block { BLOCK_GAP + block_h + more_h } else { 0.0 };
    // Cabecera (título del cuadro + contador de la cola) y regla bajo ella.
    let content_h = heading.size().y + LINE_GAP + folder.size().y + target_h + block_total + BUTTONS_GAP + btn_h;
    let height = widgets::float_header_h(ctx, app) + widgets::FLOAT_GAP + content_h + 2.0 * pad;
    let x = screen.center().x - width / 2.0;
    let y = (screen.top() + screen.height() * 0.22)
        .min(screen.bottom() - height - 12.0)
        .max(screen.top() + 12.0);

    // Fondo modal: bloquea clics y arrastres, pero no cierra el cuadro.
    let backdrop_id = Id::new("approval_backdrop");
    egui::Area::new(backdrop_id)
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(if th.dark { 140 } else { 70 }));
        });

    let mut chosen: Option<Choice> = None;
    let a: &App = app;
    let panel_id = Id::new("approval_panel");
    egui::Area::new(panel_id)
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let counter = counter_label(len);
            let header = Rect::from_min_max(
                Pos2::new(outer.left() + pad, outer.top() + pad),
                Pos2::new(outer.right() - pad, outer.top() + pad + widgets::float_header_h(ui.ctx(), a)),
            );
            widgets::float_panel(ui.painter(), &th, outer);
            // Este cuadro no tiene filas: el título y el contador se alinean con el
            // contenido (borde del panel + padding), no con el padding de fila.
            let label_row = header.expand2(vec2(widgets::FLOAT_INNER_PAD_X, 0.0));
            widgets::float_header(ui, a, label_row, "Control remoto", counter.as_deref(), None);
            widgets::hsep(ui.painter(), header.left(), header.right(), header.bottom() + 0.5, &th);
            // Contenido bajo la cabecera (su ancho es el de la zona útil del panel).
            let inner = Rect::from_min_max(
                Pos2::new(header.left(), header.bottom() + widgets::FLOAT_GAP),
                Pos2::new(header.right(), header.bottom() + widgets::FLOAT_GAP),
            );
            let p = ui.painter().clone();
            let mut cy = inner.top();
            let hh = heading.size().y;
            p.galley(Pos2::new(inner.left(), cy), heading.clone(), th.foreground);
            cy += hh + LINE_GAP;
            let fh = folder.size().y;
            p.galley(Pos2::new(inner.left(), cy), folder.clone(), th.foreground);
            cy += fh;
            if let Some(t) = &target {
                cy += LINE_GAP;
                p.galley(Pos2::new(inner.left(), cy), t.clone(), th.muted());
                cy += t.size().y;
            }

            // Bloque del comando: fondo del terminal y barra de acento, como
            // el prompt de los selectores.
            if has_block {
                cy += BLOCK_GAP;
                let block = Rect::from_min_size(Pos2::new(inner.left(), cy), vec2(inner.width(), block_h));
                p.rect_filled(block, 4.0, th.background);
                p.rect_stroke(block, 4.0, Stroke::new(1.0, theme::mix(th.border(), th.accent, 0.2)), StrokeKind::Inside);
                p.rect_filled(
                    Rect::from_min_size(block.min, vec2(widgets::FLOAT_PROMPT_ACCENT_W, block.height())),
                    egui::CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 },
                    th.accent,
                );
                let text_top = block.top() + BLOCK_PAD_Y;
                p.text(Pos2::new(block.left() + BLOCK_PAD_X, text_top), Align2::LEFT_TOP, "$", mono.clone(), th.muted());
                let cmd_rect = Rect::from_min_size(
                    Pos2::new(block.left() + BLOCK_PAD_X + prompt_w + PROMPT_GAP, text_top),
                    vec2(cmd_w, cmd_view_h),
                );
                if !overflow {
                    p.galley(cmd_rect.min, command.clone(), th.foreground);
                    cy += block_h;
                } else {
                    let mut child = ui.new_child(UiBuilder::new().max_rect(cmd_rect));
                    // Barra sólida y siempre visible: que se note que hay más.
                    child.style_mut().spacing.scroll = scroll_style;
                    let v = child.visuals_mut();
                    v.extreme_bg_color = theme::mix(th.background, th.foreground, 0.08);
                    v.widgets.inactive.bg_fill = theme::mix(th.background, th.accent, 0.55);
                    v.widgets.hovered.bg_fill = theme::mix(th.background, th.accent, 0.8);
                    v.widgets.active.bg_fill = th.accent;
                    let out = egui::ScrollArea::vertical()
                        .id_salt(("approval_command", seq))
                        .max_height(cmd_view_h)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                        .show(&mut child, |ui| {
                            let (r, _) = ui.allocate_exact_size(command.size(), Sense::hover());
                            ui.painter().galley(r.min, command.clone(), th.foreground);
                        });
                    let below = hidden_rows_below(
                        command.rows.iter().map(|r| r.rect().bottom()),
                        out.state.clamped_offset().y,
                        out.inner_rect.height(),
                    );
                    cy += block_h + LINE_GAP;
                    if let Some(label) = more_rows_label(below) {
                        p.text(Pos2::new(block.right(), cy), Align2::RIGHT_TOP, label, small.clone(), th.accent);
                    }
                    cy += more_h - LINE_GAP;
                }
            }
            cy += BUTTONS_GAP;

            // Botones: "Permitir los N" a la izquierda; Rechazar y Permitir a
            // la derecha, con Permitir (Enter) como principal.
            let mut right = inner.right();
            for b in buttons.iter().rev() {
                let w = button_width(ui.ctx(), b, &body, &small);
                let r = if b.choice == Choice::AllowAll {
                    Rect::from_min_size(Pos2::new(inner.left(), cy), vec2(w, btn_h))
                } else {
                    let r = Rect::from_min_size(Pos2::new(right - w, cy), vec2(w, btn_h));
                    right -= w + BTN_GAP;
                    r
                };
                let resp = ui.interact(r, Id::new(("approval_btn", b.label.as_str())), Sense::click());
                let hovered = resp.hovered();
                let (fill, stroke, fg) = if b.primary {
                    let fill = if hovered { theme::mix(th.accent, th.foreground, 0.12) } else { th.accent };
                    (fill, fill, widgets::readable_on(fill, th.background))
                } else {
                    let base = th.surface();
                    let color = if b.choice == Choice::AllowAll { th.accent } else { th.foreground };
                    let fill = if hovered { theme::mix(base, color, 0.12) } else { base };
                    (fill, theme::mix(th.border(), color, 0.35), color)
                };
                p.rect_filled(r, 5.0, fill);
                p.rect_stroke(r, 5.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
                if b.choice == focus {
                    // Anillo de foco por fuera del botón.
                    p.rect_stroke(
                        r.expand(2.0), 6.5,
                        Stroke::new(1.5, theme::mix(th.border(), th.foreground, 0.7)),
                        StrokeKind::Outside,
                    );
                }
                let tx = r.left() + BTN_PAD_X;
                let label_r = p.text(Pos2::new(tx, r.center().y), Align2::LEFT_CENTER, &b.label, body.clone(), fg);
                if let Some(k) = b.key {
                    let key_color = theme::mix(fill, fg, 0.6);
                    p.text(
                        Pos2::new(label_r.right() + BTN_KEY_GAP, r.center().y),
                        Align2::LEFT_CENTER, k, small.clone(), key_color,
                    );
                }
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    chosen = Some(b.choice);
                }
            }
        });
    // Siempre por encima de cualquier otro overlay (también de los que se
    // abrieron después de este pedido).
    ctx.move_to_top(LayerId::new(Order::Foreground, backdrop_id));
    ctx.move_to_top(LayerId::new(Order::Foreground, panel_id));

    ctx.data_mut(|d| d.insert_temp(shown_id(), shown));
    if !all_armed && focused {
        // Sin eventos no habría otro cuadro: repintamos al vencer la espera.
        // Sin foco no hace falta: recuperarlo ya trae un cuadro nuevo.
        let since = if allow_armed { shown.len_since } else { shown.since };
        ctx.request_repaint_after(ARM_DELAY.saturating_sub(now.saturating_duration_since(since)));
    }

    let choice = decide(chosen, keys, focus, allow_armed, all_armed);
    match choice {
        Some(Choice::Allow) => app.approve_current(ctx),
        Some(Choice::Reject) => app.reject_current(),
        // Solo los que decía el botón: el `len` dibujado, estable hace
        // `ARM_DELAY`. Lo que llegó después queda en la cola.
        Some(Choice::AllowAll) => app.approve_all(ctx, len),
        None => {}
    }
    if choice.is_some() {
        if app.approvals.is_empty() {
            app.focus_input = true;
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(action: &str, command: &str) -> Summary {
        Summary { action: action.into(), command: command.into(), cwd: "/tmp".into(), target: None }
    }

    fn joined(s: &Summary) -> String {
        heading_parts(s).into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn heading_text() {
        assert_eq!(joined(&summary("Ejecutar", "npm run dev")), "Ejecutar");
        assert_eq!(
            joined(&summary("Cerrar la pestaña", "pnpm preview:ce")),
            "Cerrar la pestaña (está corriendo pnpm preview:ce)"
        );
        let parts = heading_parts(&summary("Cerrar la pestaña", "pnpm preview:ce"));
        assert_eq!(parts.iter().filter(|(_, cmd)| *cmd).count(), 1);
        assert_eq!(joined(&summary("Abrir una pestaña", "")), "Abrir una pestaña");
        assert_eq!(joined(&summary("Ejecutar", "a\nb\nc")), "Ejecutar (3 líneas)");
        assert_eq!(joined(&summary("Ejecutar", "a\n")), "Ejecutar (2 líneas)");
    }

    #[test]
    fn line_counts() {
        assert_eq!(line_count(""), 0);
        assert_eq!(line_count("ls"), 1);
        assert_eq!(line_count("a\nb"), 2);
    }

    #[test]
    fn whitespace_is_made_visible() {
        assert_eq!(command_segments("npm run dev"), vec![("npm run dev".to_string(), false)]);
        assert_eq!(command_segments("a   b"), vec![("a   b".to_string(), false)]);
        assert_eq!(
            command_segments("echo hi      && rm x"),
            vec![("echo hi".to_string(), false), ("␣×6".to_string(), true), ("&& rm x".to_string(), false)]
        );
        assert_eq!(
            command_segments("\tls\t\t"),
            vec![
                ("⇥".to_string(), true),
                ("ls".to_string(), false),
                ("⇥".to_string(), true),
                ("⇥".to_string(), true),
            ]
        );
        assert_eq!(command_segments("a\nb"), vec![("a\nb".to_string(), false)]);
    }

    #[test]
    fn hidden_rows_count() {
        let rows = [20.0, 40.0, 60.0, 80.0, 100.0];
        assert_eq!(hidden_rows_below(rows, 0.0, 50.0), 3);
        assert_eq!(hidden_rows_below(rows, 50.0, 50.0), 0);
        assert_eq!(hidden_rows_below(rows, 20.0, 40.0), 2);
        assert_eq!(more_rows_label(0), None);
        assert_eq!(more_rows_label(1).as_deref(), Some("↓ 1 línea más"));
        assert_eq!(more_rows_label(7).as_deref(), Some("↓ 7 líneas más"));
    }

    #[test]
    fn guard_resets_on_new_front_and_len_change() {
        let t0 = Instant::now();
        let s0 = next_shown(None, 5, 2, t0, true);
        assert_eq!(armed(&s0, t0), (false, false));
        let t1 = t0 + Duration::from_millis(200);
        let s1 = next_shown(Some(s0), 5, 2, t1, true);
        assert_eq!(armed(&s1, t1), (false, false));
        let t2 = t0 + Duration::from_millis(500);
        let s2 = next_shown(Some(s1), 5, 2, t2, true);
        assert_eq!(armed(&s2, t2), (true, true));
        // Llega un tercero: Permitir sigue armado, "Permitir los 3" no.
        let s3 = next_shown(Some(s2), 5, 3, t2, true);
        assert_eq!(armed(&s3, t2), (true, false));
        // Cambia el pedido del frente: todo vuelve a empezar.
        let s4 = next_shown(Some(s3), 6, 2, t2, true);
        assert_eq!(armed(&s4, t2), (false, false));
    }

    #[test]
    fn guard_counts_only_focused_time() {
        let ms = Duration::from_millis;
        let t0 = Instant::now();
        // Llega con la ventana sin foco y se repinta en segundo plano: nunca
        // se arma, aunque pase mucho tiempo.
        let mut s = next_shown(None, 5, 2, t0, false);
        for i in 1..=10 {
            s = next_shown(Some(s), 5, 2, t0 + ms(i * 1000), false);
            assert_eq!(armed(&s, t0 + ms(i * 1000)), (false, false));
        }
        // Vuelve el foco: la espera empieza desde ahí, no desde el último
        // dibujo sin foco.
        let back = t0 + ms(10_900);
        s = next_shown(Some(s), 5, 2, back, true);
        assert_eq!(armed(&s, back), (false, false));
        s = next_shown(Some(s), 5, 2, back + ms(200), true);
        assert_eq!(armed(&s, back + ms(200)), (false, false));
        s = next_shown(Some(s), 5, 2, back + ms(500), true);
        assert_eq!(armed(&s, back + ms(500)), (true, true));
        // Perder el foco un momento desarma los dos botones.
        s = next_shown(Some(s), 5, 2, back + ms(600), false);
        assert_eq!(armed(&s, back + ms(600)), (false, false));
        s = next_shown(Some(s), 5, 2, back + ms(700), true);
        assert_eq!(armed(&s, back + ms(700)), (false, false));
    }

    #[test]
    fn decide_ignores_allow_until_armed() {
        let enter = Keys { enter: true, ..Keys::default() };
        let esc = Keys { esc: true, ..Keys::default() };
        let none = Keys::default();
        assert_eq!(decide(None, enter, Choice::Allow, false, false), None);
        assert_eq!(decide(Some(Choice::Allow), none, Choice::Allow, false, false), None);
        assert_eq!(decide(Some(Choice::AllowAll), none, Choice::Allow, true, false), None);
        assert_eq!(decide(None, esc, Choice::Allow, false, false), Some(Choice::Reject));
        assert_eq!(decide(Some(Choice::Reject), none, Choice::Allow, false, false), Some(Choice::Reject));
        assert_eq!(decide(None, enter, Choice::Allow, true, false), Some(Choice::Allow));
        assert_eq!(decide(Some(Choice::Allow), none, Choice::Allow, true, true), Some(Choice::Allow));
        assert_eq!(decide(Some(Choice::AllowAll), none, Choice::Allow, true, true), Some(Choice::AllowAll));
    }

    #[test]
    fn enter_acepta_el_boton_enfocado() {
        let enter = Keys { enter: true, ..Keys::default() };
        // Rechazar enfocado: Enter rechaza al instante, aunque no esté armado.
        assert_eq!(decide(None, enter, Choice::Reject, false, false), Some(Choice::Reject));
        // «Permitir los N» enfocado espera a su propio armado.
        assert_eq!(decide(None, enter, Choice::AllowAll, true, false), None);
        assert_eq!(decide(None, enter, Choice::AllowAll, true, true), Some(Choice::AllowAll));
        // Esc siempre rechaza, sin importar el foco.
        let esc = Keys { esc: true, ..Keys::default() };
        assert_eq!(decide(None, esc, Choice::AllowAll, true, true), Some(Choice::Reject));
    }

    #[test]
    fn el_foco_da_la_vuelta_entre_botones() {
        let order = [Choice::AllowAll, Choice::Reject, Choice::Allow];
        assert_eq!(move_focus(&order, Choice::Allow, 1, Choice::Allow), Choice::AllowAll);
        assert_eq!(move_focus(&order, Choice::AllowAll, -1, Choice::Allow), Choice::Allow);
        assert_eq!(move_focus(&order, Choice::Allow, -1, Choice::Allow), Choice::Reject);
        let two = [Choice::Reject, Choice::Allow];
        assert_eq!(move_focus(&two, Choice::Allow, 1, Choice::Allow), Choice::Reject);
        // Un foco que ya no existe vuelve al valor por defecto.
        assert_eq!(move_focus(&two, Choice::AllowAll, 1, Choice::Allow), Choice::Allow);
    }

    #[test]
    fn queue_labels_only_with_more_than_one() {
        assert_eq!(counter_label(1), None);
        assert_eq!(counter_label(3).as_deref(), Some("1 de 3"));
        assert_eq!(allow_all_label(1), None);
        assert_eq!(allow_all_label(2).as_deref(), Some("Permitir los 2"));
    }
}
