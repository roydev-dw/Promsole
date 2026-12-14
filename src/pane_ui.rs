//! Dibujo de un panel: bloques planos, línea de comandos, statusline tipo
//! lualine, barra de búsqueda y programas a pantalla completa (vim, top...).

use crate::widgets::TipExt;
use std::ops::Range;
use std::sync::Arc;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{
    Align2, Color32, CursorIcon, Event, FontId, Id, Key, Modifiers, MouseWheelUnit, PointerButton,
    Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2, pos2, vec2,
};

use crate::app::{Action, App, Overlay, PickerKind, short_path};
use crate::code_regions;
use crate::context;
use crate::icons;
use crate::model::{Block, GalleyCache, PaneId};
use crate::mouse::{MouseMode, MouseState, encode_button, motion_bytes, wheel_bytes};
use crate::structured::{ItemStatus, Segment, is_structured, parse};
use crate::term::{Cell, OutputBuffer, Style};
use crate::theme::{Theme, ensure_contrast, mix};
use crate::widgets::{self, Sep};

const PAD_X: f32 = 20.0;
/// Separación entre el último renglón del programa en curso y la statusline.
const RUNNING_BOTTOM_GAP: f32 = 6.0;
/// Margen lateral de la tarjeta dentro del área de texto.
const CARD_MARGIN_X: f32 = 8.0;
/// Radio de las esquinas de la tarjeta.
const CARD_RADIUS: f32 = 8.0;
/// Padding horizontal del contenido dentro de la tarjeta.
const CARD_PAD_X: f32 = 18.0;
/// Alto de la fila plana de un bloque terminado con éxito y sin salida.
const COLLAPSED_H: f32 = 32.0;
/// Aire entre la ruta/rama y el comando dentro de la cabecera.
const HEADER_ROW_GAP: f32 = 8.0;
/// Separación entre la tarjeta y el pie de sugerencia, y alto de este.
const HINT_GAP: f32 = 8.0;
const HINT_H: f32 = 28.0;
/// Padding vertical de la tarjeta.
const CARD_PAD_Y: f32 = 12.0;
/// Borde izquierdo del texto dentro de la tarjeta (margen + padding).
const CARD_TEXT_X: f32 = CARD_MARGIN_X + CARD_PAD_X;
/// Separación entre tarjetas.
const CARD_GAP: f32 = 8.0;
/// Separación entre tarjetas colapsadas seguidas (quedan como una lista).
const CARD_GAP_MIN: f32 = 4.0;
/// Aire a cada lado de la línea que separa la cabecera de la salida.
const CARD_SEP_GAP: f32 = 10.0;
/// Radio del punto que late en un bloque en curso.
const DOT_R: f32 = 2.5;
/// Hueco entre el icono/punto y el texto de estado.
const STATUS_GAP: f32 = 4.0;
/// Espacio entre el ícono de estado (✓/✗) y su texto: un espacio visible.
const ICON_GAP: f32 = 7.0;
/// Aire simétrico entre la regla superior y el editor de una línea, y entre
/// el editor y la statusline. El mismo valor a ambos lados deja el centro del
/// texto exactamente a mitad de camino entre las dos reglas.
const CMD_GAP: f32 = 10.0;
const CMD_BOTTOM_PAD: f32 = 12.0;
/// Margen izquierdo y derecho de la statusline.
const STATUS_MARGIN_X: f32 = 8.0;
/// Separación entre grupos de la statusline (modo / rama / carpeta / node / hora).
const STATUS_SEG_GAP: f32 = 16.0;
/// Distancia entre el icono y su texto dentro de un grupo.
const STATUS_ICON_GAP: f32 = 6.0;
/// Margen de la grilla en pantalla completa (mismo en dibujo y en coordenadas).
const GRID_PAD_X: f32 = 8.0;
const GRID_PAD_Y: f32 = 6.0;

/// Alto de la statusline: una línea y media de celda, como en lualine.
fn statusline_h(cell: Vec2) -> f32 {
    (cell.y * 1.5).round().max(20.0)
}

/// Estado de un bloque para la parte derecha de la primera fila de la
/// tarjeta: icono (●/✓/✗), texto y color de cada pieza.
struct BlockStatus {
    icon: Option<char>,
    icon_color: Color32,
    /// Punto que late mientras el bloque está en curso.
    pulse: bool,
    text: String,
    text_color: Color32,
}

/// Duración del bloque en segundos, o `None` si todavía no se sabe.
fn block_secs(block: &Block, live: Option<&OutputBuffer>) -> Option<f64> {
    if live.is_some() {
        Some((chrono::Local::now() - block.started).num_milliseconds() as f64 / 1000.0)
    } else {
        block.finished
            .map(|f| (f - block.started).num_milliseconds() as f64 / 1000.0)
    }
}

/// Icono y texto del estado del bloque (a la derecha de `~/ruta · rama`):
/// en curso un punto ámbar que late con «en curso · 33.7s»; terminado con
/// éxito «✓» y la duración; fallido «✗ salida N · 1.2s» en rojo. Con los
/// timestamps activos la hora va antes, en el mismo color tenue.
fn block_status(
    block: &Block,
    live: Option<&OutputBuffer>,
    timestamps: bool,
    th: &Theme,
) -> BlockStatus {
    let failed = block.failed();
    let hour = block.started.format("%H:%M:%S").to_string();
    if live.is_some() {
        let secs = block_secs(block, live).unwrap_or(0.0);
        return BlockStatus {
            icon: None,
            icon_color: th.warning(),
            pulse: true,
            text: format!("en curso · {}", fmt_duration(secs)),
            text_color: th.warning(),
        };
    }
    let secs = block_secs(block, live);
    let mut text = match secs {
        Some(s) if failed => {
            format!("salida {} · {}", block.exit_code.unwrap_or(1), fmt_duration(s))
        }
        Some(s) => fmt_duration(s),
        // Ni en curso ni terminado: sólo la hora de arranque.
        None => {
            return BlockStatus {
                icon: None,
                icon_color: th.faint(),
                pulse: false,
                text: hour,
                text_color: th.faint(),
            }
        }
    };
    if timestamps && !text.is_empty() {
        text = format!("{hour} · {text}");
    }
    let (icon, icon_color, text_color) = if failed {
        (Some('✗'), th.error(), th.error())
    } else {
        (Some('✓'), th.success(), th.faint())
    };
    BlockStatus {
        icon,
        icon_color,
        pulse: false,
        text,
        text_color,
    }
}

/// Ancho de contenido de la tarjeta: el panel menos el margen y el padding de
/// la tarjeta a cada lado. Debe coincidir con las columnas del pty para que la
/// salida no se envuelva antes ni después que la tarjeta.
fn card_inner_width(width: f32) -> f32 {
    (width - CARD_TEXT_X * 2.0).max(80.0)
}

/// Cantidad de ancho reservado a la derecha de la primera fila (estado +
/// icono + punto que late) para que la ruta no lo pise.
fn status_reserve(p: &egui::Painter, small: &FontId, status: &BlockStatus) -> f32 {
    let text_w = p
        .layout_no_wrap(status.text.clone(), small.clone(), status.text_color)
        .size()
        .x;
    let icon_w = status
        .icon
        .map(|c| {
            p.layout_no_wrap(c.to_string(), small.clone(), status.icon_color)
                .size()
                .x
        })
        .unwrap_or(0.0)
        + if status.icon.is_some() { ICON_GAP } else { 0.0 };
    let dot_w = if status.pulse { DOT_R * 2.0 + STATUS_GAP } else { 0.0 };
    text_w + icon_w + dot_w
}

/// Fila compacta de un bloque terminado con éxito y sin salida: la tarjeta
/// entera cabe en una línea.
fn is_collapsed(block: &Block, live: Option<&OutputBuffer>) -> bool {
    live.is_none() && block.finished.is_some() && !block.failed() && block.output.is_empty()
}

/// Separación entre dos tarjetas: sólo 4 px si las dos son filas compactas
/// seguidas, así las que no tienen salida se leen como una lista.
fn card_gap(prev: bool, next: bool) -> f32 {
    if prev && next {
        CARD_GAP_MIN
    } else {
        CARD_GAP
    }
}

/// Relleno y borde de la tarjeta: seleccionada o marcada por la búsqueda
/// lleva borde del acento; fallida, borde rojizo; bajo el puntero, fondo
/// levemente más claro.
fn card_style(
    th: &Theme,
    selected: bool,
    hovered: bool,
    failed: bool,
    highlighted: bool,
) -> (Color32, Stroke) {
    let base = mix(th.background, th.foreground, 0.03);
    let fill = if selected {
        mix(base, th.accent, 0.08)
    } else if hovered {
        mix(th.background, th.foreground, 0.05)
    } else {
        base
    };
    let borde = mix(th.background, th.foreground, 0.12);
    let stroke = if selected || highlighted {
        Stroke::new(1.5, th.accent)
    } else if failed {
        Stroke::new(1.0, mix(borde, th.error(), 0.6))
    } else {
        Stroke::new(1.0, borde)
    };
    (fill, stroke)
}

/// Opacidad del punto que late: `sin(t*4)` llevado a 0.4..1.0.
fn pulse_alpha(t: f64) -> f32 {
    (0.7 + 0.3 * (t * 4.0).sin()) as f32
}

/// Alto de la cabecera de un bloque en curso (ruta · rama + comando), sin el
/// padding de la tarjeta. Lo usa `show_pane` para dejarle filas al pty.
fn running_header_h(
    p: &egui::Painter,
    ctx: &egui::Context,
    th: &Theme,
    font: &FontId,
    small: &FontId,
    block: &Block,
    width: f32,
) -> f32 {
    let inner_w = card_inner_width(width);
    let status = block_status(block, None, false, th);
    let reserve = status_reserve(p, small, &status);
    card_header(ctx, p, th, font, small, block, inner_w, reserve).height()
}

/// Ancho de envolvimiento de la salida: exactamente las columnas del pty por
/// el ancho de una celda. Es el ancho completo del panel menos `PAD_X` a cada
/// lado, redondeado hacia abajo a celda (lo mismo que usa `s.resize`).
fn output_wrap(cols: u16, cell_x: f32) -> f32 {
    cols as f32 * cell_x
}

/// Corta por la derecha (conserva el inicio), añadiendo `…` al final.
fn truncate_right_text(
    p: &egui::Painter,
    text: &str,
    font: &FontId,
    color: Color32,
    max: f32,
) -> String {
    let w = |s: &str| {
        p.layout_no_wrap(s.to_string(), font.clone(), color)
            .size()
            .x
    };
    if w(text) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let s: String = chars[..keep]
            .iter()
            .copied()
            .chain(std::iter::once('…'))
            .collect();
        if w(&s) <= max {
            return s;
        }
    }
    "…".to_string()
}

/// Rompe el comando en renglones explícitos: la primera línea deja sitio a la
/// metadata (`salida N`, hora, duración) y las siguientes usan todo el ancho.
/// Los saltos se meten a mano porque `LayoutJob.wrap` aplica el mismo ancho a
/// todas las líneas; así la sangría colgante sigue alineada con el comando.
///
/// `split_command_lines` es pura (sólo depende de una función de medida) para
/// poder verificar que ningún fragmento se pierde: una palabra más larga que
/// el ancho se parte por caracteres en vez de recortarse.
fn split_command_lines<F: Fn(&str) -> f32>(
    text: &str,
    width: F,
    first_w: f32,
    rest_w: f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut first = true;
    for para in text.split('\n') {
        let mut line = String::new();
        let mut word: String = String::new();
        let mut words = para.split(' ');
        loop {
            if word.is_empty() {
                let Some(next) = words.next() else { break };
                word.push_str(next);
            }
            let limit = if first { first_w } else { rest_w };
            let candidate = if line.is_empty() {
                word.clone()
            } else {
                format!("{line} {word}")
            };
            if width(&candidate) <= limit {
                line = candidate;
                word.clear();
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                first = false;
                continue; // reintentar la misma palabra en la siguiente línea
            }
            // La palabra sola no cabe: partirla por caracteres, sin perder ninguno.
            let mut part = String::new();
            let mut tail = String::new();
            for ch in word.chars() {
                let next = format!("{part}{ch}");
                if !part.is_empty() && width(&next) > limit {
                    tail.push(ch);
                } else {
                    part = next;
                }
            }
            if part.is_empty() {
                // Ancho más estrecho que un glifo: se emite igual para no perder texto.
                part.push(word.chars().next().unwrap_or(' '));
                tail = word.chars().skip(1).collect();
            }
            lines.push(part);
            first = false;
            word = tail;
        }
        lines.push(std::mem::take(&mut line));
        // La metadata sólo convive con la PRIMERA línea física del encabezado.
        first = false;
    }
    lines
}

/// Cabecera de la tarjeta en dos filas: `~/ruta · rama` arriba (la ruta en
/// ámbar, la rama en gris) y `> comando` debajo. El comando va desplazado el
/// ancho del prompt, así sus continuaciones caen justo debajo de él.
struct CardHeader {
    row1: Arc<egui::Galley>,
    prompt: Arc<egui::Galley>,
    command: Arc<egui::Galley>,
    command_offset: egui::Vec2,
}

impl CardHeader {
    fn height(&self) -> f32 {
        self.row1.size().y + HEADER_ROW_GAP + self.command.size().y
    }
}

/// Fuente del comando en la cabecera: la del terminal, en negrita y un poco
/// más grande que la base.
fn command_font(font: &FontId) -> FontId {
    crate::fonts::mono_bold(font.size * 1.2)
}

fn card_header(
    ctx: &egui::Context,
    p: &egui::Painter,
    th: &Theme,
    font: &FontId,
    small: &FontId,
    block: &Block,
    inner_w: f32,
    right_reserve: f32,
) -> CardHeader {
    let mut job = LayoutJob::default();
    job.wrap.max_width = inner_w;
    let path_max = (inner_w - right_reserve).max(60.0);
    let path = widgets::truncate_left(
        p,
        &short_path(&block.cwd),
        font.clone(),
        th.warning(),
        path_max,
    );
    job.append(
        &path,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: th.warning(),
            ..Default::default()
        },
    );
    if !block.git_branch.is_empty() {
        let branch = truncate_right_text(
            p,
            &block.git_branch,
            font,
            th.muted(),
            (inner_w * 0.4).min(small.size * 22.0),
        );
        job.append(
            " · ",
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: th.muted(),
                ..Default::default()
            },
        );
        job.append(
            &branch,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: th.muted(),
                ..Default::default()
            },
        );
    }
    let row1 = ctx.fonts_mut(|f| f.layout_job(job));
    let cmd_font = command_font(font);
    let prompt = ctx.fonts_mut(|f| {
        f.layout_job(LayoutJob::simple_singleline(
            "❯ ".to_string(),
            cmd_font.clone(),
            th.accent,
        ))
    });
    let lead = prompt.size().x;
    let avail = (inner_w - lead).max(48.0);
    // El job se arma FUERA de fonts_mut: command_job mide con el painter, que
    // vuelve a tomar el candado de fuentes (deadlock si se anida).
    let cmd_job = command_job(p, &block.command, &cmd_font, th.foreground, avail, avail);
    let command = ctx.fonts_mut(|f| f.layout_job(cmd_job));
    CardHeader {
        row1,
        prompt,
        command,
        // Sólo desplazamiento horizontal: la fila 2 ya parte bajo la fila 1.
        command_offset: vec2(lead, 0.0),
    }
}

fn command_job(
    p: &egui::Painter,
    text: &str,
    font: &FontId,
    color: Color32,
    first_w: f32,
    rest_w: f32,
) -> LayoutJob {
    let fmt = TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let width = |s: &str| {
        p.layout_no_wrap(s.to_string(), font.clone(), color)
            .size()
            .x
    };
    let lines = split_command_lines(text, &width, first_w, rest_w);
    let mut job = LayoutJob::default();
    job.wrap.max_width = rest_w.max(first_w);
    job.wrap.break_anywhere = true;
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            job.append("\n", 0.0, fmt.clone());
        }
        if !line.is_empty() {
            job.append(line, 0.0, fmt.clone());
        }
    }
    job
}

/// (filas, columnas) del pty para un área ya libre de statusline/editor.
/// `reserved_v` es el encabezado del bloque en ejecución y su padding vertical.
fn pty_size(area: Rect, cell: Vec2, reserved_v: f32, pad_x: f32) -> (u16, u16) {
    let cols = ((area.width() - pad_x * 2.0) / cell.x).floor().max(10.0) as u16;
    let rows = ((area.height() - reserved_v) / cell.y).floor().max(2.0) as u16;
    (rows, cols)
}

/// Colores efectivos de una celda (primer plano, fondo): bold→brillante,
/// inverse, dim y adaptación de contraste. Fuente única para el texto, los
/// fondos y los caracteres de recuadro.
fn cell_colors(
    th: &Theme,
    s: &Style,
    adapt: bool,
    min_contrast: f32,
) -> (Color32, Option<Color32>) {
    let mut fg = th.color_adapted(s.fg, true, adapt).unwrap_or(th.foreground);
    let mut bg = th.color_adapted(s.bg, false, adapt);
    if s.bold {
        if let Some(crate::term::TColor::Idx(i @ 0..=7)) = s.fg {
            fg = th.ansi[i as usize + 8];
        }
    }
    if s.inverse {
        let b = bg.unwrap_or(th.background);
        bg = Some(fg);
        fg = b;
    }
    let effective_bg = bg.unwrap_or(th.background);
    if s.dim {
        fg = mix(th.background, fg, 0.6);
    }
    // Sólo se toca el texto de los programas, nunca la UI propia. El dim
    // (SGR 2) se conserva, pero con un piso de 3:1 para que siga legible.
    if min_contrast > 1.0 {
        let ratio = if s.dim {
            min_contrast.min(3.0)
        } else {
            min_contrast
        };
        fg = ensure_contrast(fg, effective_bg, ratio, th.foreground, th.background);
    }
    (fg, bg)
}

fn text_format(
    th: &Theme,
    font: &FontId,
    s: &Style,
    adapt: bool,
    min_contrast: f32,
    line_h: f32,
) -> TextFormat {
    let (fg, bg) = cell_colors(th, s, adapt, min_contrast);
    TextFormat {
        font_id: font.clone(),
        color: fg,
        background: bg.unwrap_or(Color32::TRANSPARENT),
        // Altura de fila explícita: todas las filas miden lo mismo (aunque
        // haya glifos de fuentes de respaldo más altas) y el texto queda
        // centrado verticalmente en su celda, como en CSS.
        line_height: Some(line_h),
        italics: s.italic,
        underline: if s.underline {
            Stroke::new(1.0, fg)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    }
}

/// Dibuja una línea tenue antes de cada mensaje del usuario, a todo el ancho
/// del área de texto menos una celda a cada lado. Va a mitad de la fila vacía
/// que precede al mensaje o, si no la hay, en el borde superior de su primera
/// fila. Se dibuja ANTES del texto y no tapa ningún fondo de la grilla.
fn paint_prompt_separators(
    p: &egui::Painter,
    th: &Theme,
    prompts: &[Range<usize>],
    lines: &[String],
    line_rect: impl Fn(usize) -> Option<Rect>,
    cell_w: f32,
    text_left: f32,
    text_right: f32,
) {
    let x0 = text_left + cell_w;
    let x1 = (text_right - cell_w).max(x0);
    let stroke = Stroke::new(1.0, th.border());
    for range in prompts {
        let Some(first) = line_rect(range.start) else {
            continue;
        };
        let y = if range.start > 0
            && lines
                .get(range.start - 1)
                .is_some_and(|l| l.trim().is_empty())
        {
            line_rect(range.start - 1)
                .map(|prev| prev.center().y)
                .unwrap_or(first.top())
        } else {
            first.top()
        };
        p.hline(egui::Rangef::new(x0, x1), y, stroke);
    }
}

/// Arma el job de un slice de líneas (con colores ANSI). Los rangos OSC 8 se
/// calculan aparte porque dependen del buffer completo.
fn output_job(
    lines: &[Vec<Cell>],
    th: &Theme,
    font: &FontId,
    wrap: f32,
    adapt: bool,
    min_contrast: f32,
    line_h: f32,
) -> (LayoutJob, Vec<(usize, crate::boxdraw::BoxGlyph, Color32)>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.wrap.break_anywhere = true;
    let mut char_index = 0usize;
    let mut box_chars = Vec::new();
    for (li, line) in lines.iter().enumerate() {
        let mut start = 0;
        while start < line.len() {
            let st = line[start].style;
            let mut end = start;
            let mut text = String::new();
            while end < line.len() && line[end].style == st {
                text.push(line[end].ch);
                end += 1;
            }
            if end == line.len() && st.bg.is_none() && !st.inverse {
                let trimmed = text.trim_end().len();
                text.truncate(trimmed);
            }
            let fmt = text_format(th, font, &st, adapt, min_contrast, line_h);
            // Divide el texto en tramos: caracteres normales y caracteres de recuadro.
            // Los de recuadro se pintan con TRANSPARENT para dibujarlos luego con geometría.
            let mut pending = String::new();
            for ch in text.chars() {
                if let Some(glyph) = crate::boxdraw::box_segments(ch) {
                    if !pending.is_empty() {
                        job.append(&pending, 0.0, fmt.clone());
                        char_index += pending.chars().count();
                        pending.clear();
                    }
                    // Carácter de recuadro: color transparente, guardamos info para pintar después.
                    let transparent_fmt = TextFormat {
                        color: Color32::TRANSPARENT,
                        ..fmt.clone()
                    };
                    job.append(&ch.to_string(), 0.0, transparent_fmt);
                    box_chars.push((char_index, glyph, fmt.color));
                    char_index += 1;
                } else {
                    pending.push(ch);
                }
            }
            if !pending.is_empty() {
                job.append(&pending, 0.0, fmt);
                char_index += pending.chars().count();
            }
            start = end;
        }
        if li + 1 < lines.len() {
            let fmt = text_format(th, font, &Style::default(), adapt, min_contrast, line_h);
            job.append("\n", 0.0, fmt);
            char_index += 1;
        }
    }
    (job, box_chars)
}

/// Texto plano de una línea de celdas, sin el relleno final.
fn line_text(line: &[Cell]) -> String {
    let s: String = line.iter().map(|c| c.ch).collect();
    s.trim_end().to_string()
}

fn cached_galley(
    ctx: &egui::Context,
    cache: &mut Option<GalleyCache>,
    buf: &OutputBuffer,
    th: &Theme,
    font: &FontId,
    wrap: f32,
    adapt: bool,
    min_contrast: f32,
    line_h: f32,
) -> Arc<egui::Galley> {
    let mut theme_key = th
        .background
        .to_array()
        .iter()
        .fold(th.name.len() as u64, |a, &b| a * 31 + b as u64);
    for c in [th.foreground, th.accent].iter().chain(th.ansi.iter()) {
        theme_key = theme_key
            .wrapping_mul(31)
            .wrapping_add(c.to_array().iter().fold(0u64, |a, &b| a * 31 + b as u64));
    }
    let key = (
        buf.version,
        wrap.round() as u32,
        (font.size * 10.0) as u32,
        theme_key,
        adapt,
        min_contrast.to_bits(),
        line_h.to_bits(),
    );
    if let Some(c) = cache {
        if c.key == key {
            return c.galley.clone();
        }
    }
    // Sólo se maquetan las últimas líneas: un bloque de decenas de miles de
    // líneas no puede armarse entero en cada cuadro.
    let all = buf.trimmed_lines();
    let lines = &all[crate::term::display_skip(all.len())..];
    let (job, box_chars) = output_job(lines, th, font, wrap, adapt, min_contrast, line_h);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let texts: Vec<String> = lines.iter().map(|l| line_text(l)).collect();
    let refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
    *cache = Some(GalleyCache {
        key,
        galley: galley.clone(),
        // Rangos OSC 8: la misma cuenta de caracteres que construyó el job.
        osc8_links: buf.osc8_ranges(),
        box_chars,
        segments: Arc::new(parse(&refs)),
    });
    galley
}

/// Enlace bajo `pos` (coordenadas relativas al galley). Los archivos sólo
/// cuentan si existen respecto de `cwd`.
fn link_in_galley(
    galley: &egui::Galley,
    pos: egui::Vec2,
    cwd: &std::path::Path,
) -> Option<(Range<usize>, crate::links::LinkTarget)> {
    let mut idx = galley.cursor_from_pos(pos).index.0;
    // El cursor cae entre caracteres: con el puntero en la mitad izquierda de
    // un carácter ya apunta a él; en la derecha, al siguiente.
    if idx > 0 && pos.x < galley.pos_from_cursor(CCursor::new(idx)).min.x {
        idx -= 1;
    }
    link_at_index(galley.text(), idx, cwd)
}

/// Enlace que cubre el carácter `idx` de `text` (líneas separadas por `\n`;
/// índices en caracteres). Los archivos sólo cuentan si existen respecto de `cwd`.
fn link_at_index(
    text: &str,
    idx: usize,
    cwd: &std::path::Path,
) -> Option<(Range<usize>, crate::links::LinkTarget)> {
    use crate::links::{LinkTarget, find_links, resolve_file};
    let mut off = 0;
    for line in text.split('\n') {
        let n = line.chars().count();
        if idx >= off && idx < off + n {
            return find_links(line).into_iter().find_map(|(r, t)| {
                let r = r.start + off..r.end + off;
                if !r.contains(&idx) {
                    return None;
                }
                if let LinkTarget::File { path, .. } = &t {
                    resolve_file(cwd, path)?;
                }
                Some((r, t))
            });
        }
        off += n + 1;
    }
    None
}

/// Subraya un rango de caracteres del galley (respeta saltos por ancho).
fn paint_link_underline(
    painter: &egui::Painter,
    galley: &egui::Galley,
    origin: egui::Pos2,
    range: Range<usize>,
    color: Color32,
) {
    // (y inferior, x0, x1) por fila visual.
    let mut segs: Vec<(f32, f32, f32)> = Vec::new();
    for i in range {
        let a = galley.pos_from_cursor(CCursor::new(i));
        let b = galley.pos_from_cursor(CCursor::new(i + 1));
        let x1 = if (a.min.y - b.min.y).abs() < 0.5 {
            b.min.x
        } else {
            a.max.x
        };
        match segs.last_mut() {
            Some(s) if (s.0 - a.max.y).abs() < 0.5 => s.2 = x1.max(s.2),
            _ => segs.push((a.max.y, a.min.x, x1)),
        }
    }
    for (y, x0, x1) in segs {
        painter.hline(
            origin.x + x0..=origin.x + x1,
            origin.y + y - 1.0,
            Stroke::new(1.0, color),
        );
    }
}

/// What a block row asks the pane to do after it's drawn.
enum BlockEvent {
    Select(usize),
    CopyCommand(usize),
    CopyOutput(usize),
    CopyMarkdown(usize),
    CopyBoth(usize),
    Reinput(usize),
    /// Escribe un texto en la línea de comandos sin ejecutarlo (pie de sugerencia).
    EscribirEntrada(String),
    Rerun(usize),
    ClosePane,
}

// ------------------------------------------------- vista estructurada (F3)

/// Ancho mínimo de una mini-tarjeta clave/valor.
const KV_MIN_W: f32 = 160.0;
const KV_GAP: f32 = 8.0;
const KV_PAD: f32 = 11.0;
const KV_RADIUS: f32 = 5.0;
/// Aire entre la etiqueta y el valor de una mini-tarjeta.
const KV_LABEL_GAP: f32 = 4.0;
/// Aire entre el valor y su nota entre paréntesis.
const KV_NOTE_GAP: f32 = 7.0;
/// Columna del icono en la lista con estado: el texto arranca 13 pt a su derecha.
const ITEM_ICON_W: f32 = 13.0;
/// Alto de cada renglón de la lista con estado.
const ITEM_PITCH: f32 = 22.0;
const WARN_PAD: f32 = 12.0;
/// Alto de cada renglón del detalle del banner.
const WARN_PITCH: f32 = 16.0;
/// Aire entre el separador de sección y su título.
const SECTION_RULE_GAP: f32 = 20.0;
/// Padding horizontal y separación del botón «Texto original» en la cabecera.
const TOGGLE_PAD_X: f32 = 10.0;
const TOGGLE_GAP: f32 = 12.0;
/// Aire entre el icono y el texto del botón, y alto extra sobre el texto.
const TOGGLE_ICON_GAP: f32 = 6.0;
const TOGGLE_PAD_Y: f32 = 10.0;

/// Texto de un trozo medido como etiqueta seleccionable (arrastrar para
/// seleccionar, ⌘C para copiar). Devuelve `true` si se hizo clic.
fn selectable_galley(ui: &mut egui::Ui, pos: egui::Pos2, g: &Arc<egui::Galley>) -> bool {
    let label = egui::Label::new(egui::WidgetText::from(g.clone())).selectable(true);
    ui.put(Rect::from_min_size(pos, g.size()), label).clicked()
}

/// Columnas de la grilla clave/valor para un ancho interior dado, acotadas a
/// la cantidad de ítems: así las tarjetas reparten TODO el ancho.
fn kv_columns(width: f32, items: usize) -> usize {
    (((width + KV_GAP) / (KV_MIN_W + KV_GAP)).floor() as usize).clamp(1, items.max(1))
}

/// Ancho de cada tarjeta de la grilla para `cols` columnas en `width`.
fn kv_cell_width(width: f32, cols: usize) -> f32 {
    (width - KV_GAP * (cols - 1) as f32) / cols as f32
}

/// Fondo del banner de aviso.
fn warn_bg(th: &Theme) -> Color32 {
    mix(th.background, th.warning(), 0.10)
}

/// Línea superior y borde del banner de aviso.
fn warn_line(th: &Theme) -> Color32 {
    mix(th.background, th.warning(), 0.25)
}

/// Título del banner: el ámbar llevado un 40% hacia el primer plano.
fn warn_title_color(th: &Theme) -> Color32 {
    mix(th.warning(), th.foreground, 0.4)
}

/// Texto del detalle del banner: el ámbar mezclado 0.35 con el fondo, subido
/// a contraste >= 4.5:1 sobre el banner si el tema no alcanza.
fn warn_detail_color(th: &Theme) -> Color32 {
    let bg = warn_bg(th);
    ensure_contrast(mix(th.warning(), th.background, 0.35), bg, 4.5, th.foreground, th.background)
}

/// Separador de la tarjeta (bajo la cabecera y entre secciones).
fn card_rule(th: &Theme) -> Color32 {
    mix(th.background, th.foreground, 0.10)
}

/// Fondo de una mini-tarjeta clave/valor.
fn kv_fill(th: &Theme) -> Color32 {
    mix(th.background, th.foreground, 0.05)
}

fn kv_border(th: &Theme) -> Color32 {
    mix(th.background, th.foreground, 0.12)
}

/// Valor que se muestra como `—` tenue en las tarjetas clave/valor.
fn kv_value_is_empty(value: &str) -> bool {
    matches!(value.trim(), "" | "-" | "—" | "\"\"" | "null")
}

/// Separa `X (nota)` en `X` y `nota`; sin paréntesis final devuelve todo como valor.
fn kv_split_note(value: &str) -> (&str, Option<&str>) {
    let v = value.trim();
    if let Some(body) = v.strip_suffix(')') {
        if let Some(open) = body.rfind(" (") {
            let main = body[..open].trim_end();
            let note = body[open + 2..].trim();
            if !main.is_empty() && !note.is_empty() {
                return (main, Some(note));
            }
        }
    }
    (v, None)
}

/// ¿El token parece una ruta o un archivo?
fn token_is_path(token: &str) -> bool {
    let t = token.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '\''));
    if t.is_empty() {
        return false;
    }
    if t.contains('/') || t.starts_with('~') || t.starts_with("./") || t.starts_with("../") {
        return true;
    }
    match t.rfind('.') {
        Some(i) if i > 0 => {
            let ext = &t[i + 1..];
            (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphabetic())
        }
        _ => false,
    }
}

fn token_is_delta(token: &str, sign: char) -> bool {
    token
        .strip_prefix(sign)
        .map(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(false)
}

fn color_de_palabra(palabra: &str, th: &Theme) -> Color32 {
    if palabra == "→" || palabra == "->" {
        th.faint()
    } else if token_is_delta(palabra, '+') {
        th.success()
    } else if token_is_delta(palabra, '-') {
        th.error()
    } else if token_is_path(palabra) {
        th.foreground
    } else {
        mix(th.foreground, th.background, 0.2)
    }
}

fn agregar_trozo(runs: &mut Vec<(String, Color32)>, texto: &str, color: Color32) {
    if texto.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some((previo, c)) if *c == color => previo.push_str(texto),
        _ => runs.push((texto.to_string(), color)),
    }
}

/// Parte el texto de un ítem en trozos de color: texto base, rutas, flechas y
/// paréntesis tenues, y deltas `+N` / `-N`.
fn item_runs(text: &str, th: &Theme) -> Vec<(String, Color32)> {
    let base = mix(th.foreground, th.background, 0.2);
    let mut runs: Vec<(String, Color32)> = Vec::new();
    let mut profundidad = 0usize;
    let mut palabra = String::new();
    for ch in text.chars() {
        if profundidad > 0 {
            agregar_trozo(&mut runs, &ch.to_string(), th.faint());
            match ch {
                '(' => profundidad += 1,
                ')' => profundidad -= 1,
                _ => {}
            }
            continue;
        }
        if ch == '(' || ch.is_whitespace() {
            let color = color_de_palabra(&palabra, th);
            agregar_trozo(&mut runs, &palabra, color);
            palabra.clear();
            if ch == '(' {
                profundidad = 1;
                agregar_trozo(&mut runs, "(", th.faint());
            } else {
                agregar_trozo(&mut runs, &ch.to_string(), base);
            }
        } else {
            palabra.push(ch);
        }
    }
    let color = color_de_palabra(&palabra, th);
    agregar_trozo(&mut runs, &palabra, color);
    runs
}

/// Colores de cada palabra del texto de un pie de sugerencia: nombre y resto en
/// tenue, versión vieja en magenta ANSI, flecha tenue y versión nueva en verde.
fn hint_runs(text: &str, th: &Theme) -> Vec<(String, Color32)> {
    let palabras: Vec<&str> = text.split_whitespace().collect();
    let flecha = palabras.iter().position(|p| *p == "→" || *p == "->");
    let mut runs = Vec::new();
    for (i, palabra) in palabras.iter().enumerate() {
        let color = match flecha {
            Some(f) if i + 1 == f => th.ansi[5],
            Some(f) if i == f => th.faint(),
            Some(f) if i == f + 1 => th.success(),
            _ => th.muted(),
        };
        if i > 0 {
            runs.push((" ".to_string(), th.muted()));
        }
        runs.push((palabra.to_string(), color));
    }
    runs
}

type BoxChars = Vec<(usize, crate::boxdraw::BoxGlyph, Color32)>;

/// Un segmento ya medido: su alto se conoce antes de reservar la tarjeta.
enum Laid {
    Section {
        galley: Arc<egui::Galley>,
        separator: bool,
    },
    Grid {
        cells: Vec<(Arc<egui::Galley>, Arc<egui::Galley>)>,
        cols: usize,
        cell_w: f32,
        row_h: Vec<f32>,
    },
    Items(Vec<(ItemStatus, Arc<egui::Galley>)>),
    Warning {
        icon: Arc<egui::Galley>,
        title: Arc<egui::Galley>,
        detail: Option<Arc<egui::Galley>>,
        flush: bool,
    },
    Text {
        galley: Arc<egui::Galley>,
        box_chars: BoxChars,
    },
}

impl Laid {
    fn height(&self) -> f32 {
        match self {
            Laid::Section { galley, separator } => {
                let lead = if *separator {
                    CARD_SEP_GAP + 1.0 + SECTION_RULE_GAP
                } else {
                    CARD_SEP_GAP
                };
                lead + galley.size().y
            }
            Laid::Grid { row_h, .. } => {
                row_h.iter().sum::<f32>() + KV_GAP * row_h.len().saturating_sub(1) as f32
            }
            Laid::Items(items) => items.iter().map(|(_, g)| g.size().y).sum::<f32>(),
            Laid::Warning { title, detail, .. } => {
                2.0 * WARN_PAD
                    + title.size().y
                    + detail.as_ref().map(|d| 4.0 + d.size().y).unwrap_or(0.0)
            }
            Laid::Text { galley, .. } => galley.size().y,
        }
    }
}

/// Espacio entre un encabezado de sección y su contenido: el mismo para
/// cualquier tipo de contenido (tarjetas, lista, aviso o texto).
const SECTION_GAP: f32 = 15.0;

/// Espacio que sigue al segmento `prev`.
fn laid_gap_after(prev: &Laid) -> f32 {
    if matches!(prev, Laid::Section { .. }) {
        SECTION_GAP
    } else {
        CARD_SEP_GAP
    }
}

fn laid_total_height(laid: &[Laid]) -> f32 {
    laid.iter().map(Laid::height).sum::<f32>()
        + laid
            .iter()
            .take(laid.len().saturating_sub(1))
            .map(laid_gap_after)
            .sum::<f32>()
}

fn line_is_blank(line: &[Cell]) -> bool {
    line.iter().all(|c| c.ch.is_whitespace())
}

/// Mide todos los segmentos para el ancho interior `w`.
#[allow(clippy::too_many_arguments)]
fn layout_structured(
    ctx: &egui::Context,
    p: &egui::Painter,
    th: &Theme,
    font: &FontId,
    segs: &[Segment],
    lines: &[Vec<Cell>],
    w: f32,
    adapt: bool,
    min_contrast: f32,
    line_h: f32,
) -> Vec<Laid> {
    let mut out = Vec::new();
    for seg in segs {
        match seg {
            Segment::Section(title) => {
                let titulo_font = FontId::new(font.size * 0.8, font.family.clone());
                let mut job = LayoutJob::default();
                job.wrap.max_width = w;
                job.wrap.break_anywhere = true;
                job.append(
                    &title.to_uppercase(),
                    0.0,
                    TextFormat {
                        font_id: titulo_font.clone(),
                        color: th.muted(),
                        extra_letter_spacing: titulo_font.size * 0.15,
                        ..Default::default()
                    },
                );
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                out.push(Laid::Section {
                    galley,
                    separator: !out.is_empty(),
                });
            }
            Segment::KeyValues(pairs) => {
                let cols = kv_columns(w, pairs.len());
                let cell_w = kv_cell_width(w, cols);
                let inner = (cell_w - 2.0 * KV_PAD).max(20.0);
                let label_font = FontId::new(font.size * 0.95, font.family.clone());
                let value_font = FontId::new(font.size * 1.2, font.family.clone());
                let mut cells = Vec::new();
                for (k, v) in pairs {
                    // Truncar mide con el painter: va antes de tomar fonts_mut.
                    let k = truncate_right_text(p, k, &label_font, th.muted(), inner);
                    let kg = ctx.fonts_mut(|f| {
                        f.layout_job(LayoutJob::simple_singleline(
                            k,
                            label_font.clone(),
                            th.muted(),
                        ))
                    });
                    let vg = if kv_value_is_empty(v) {
                        ctx.fonts_mut(|f| {
                            f.layout_job(LayoutJob::simple_singleline(
                                "—".to_string(),
                                value_font.clone(),
                                th.faint(),
                            ))
                        })
                    } else {
                        let (principal, nota) = kv_split_note(v);
                        let nota_w = nota
                            .map(|n| {
                                p.layout_no_wrap(n.to_string(), label_font.clone(), th.faint())
                                    .size()
                                    .x
                                    + KV_NOTE_GAP
                            })
                            .unwrap_or(0.0);
                        let principal = truncate_right_text(
                            p,
                            principal,
                            &value_font,
                            th.foreground,
                            (inner - nota_w).max(20.0),
                        );
                        let mut job = LayoutJob::default();
                        job.append(
                            &principal,
                            0.0,
                            TextFormat {
                                font_id: value_font.clone(),
                                color: th.foreground,
                                ..Default::default()
                            },
                        );
                        if let Some(n) = nota {
                            job.append(
                                n,
                                KV_NOTE_GAP,
                                TextFormat {
                                    font_id: label_font.clone(),
                                    color: th.faint(),
                                    ..Default::default()
                                },
                            );
                        }
                        ctx.fonts_mut(|f| f.layout_job(job))
                    };
                    cells.push((kg, vg));
                }
                let row_h = cells
                    .chunks(cols)
                    .map(|row| {
                        row.iter()
                            .map(|(k, v)| 2.0 * KV_PAD + k.size().y + KV_LABEL_GAP + v.size().y)
                            .fold(0.0, f32::max)
                    })
                    .collect();
                out.push(Laid::Grid {
                    cells,
                    cols,
                    cell_w,
                    row_h,
                });
            }
            Segment::Items(items) => {
                let item_font = FontId::new(font.size * 1.15, font.family.clone());
                let items = items
                    .iter()
                    .map(|it| {
                        let mut job = LayoutJob::default();
                        job.wrap.max_width = w - ITEM_ICON_W;
                        job.wrap.break_anywhere = true;
                        for (trozo, color) in item_runs(&it.text, th) {
                            job.append(
                                &trozo,
                                0.0,
                                TextFormat {
                                    font_id: item_font.clone(),
                                    color,
                                    line_height: Some(ITEM_PITCH),
                                    ..Default::default()
                                },
                            );
                        }
                        (it.status, ctx.fonts_mut(|f| f.layout_job(job)))
                    })
                    .collect();
                out.push(Laid::Items(items));
            }
            Segment::Warning { title, detail } => {
                let icon = ctx.fonts_mut(|f| {
                    f.layout_job(LayoutJob::simple_singleline(
                        "▲ ".to_string(),
                        font.clone(),
                        th.warning(),
                    ))
                });
                let iw = w - 2.0 * WARN_PAD - icon.size().x;
                let mut job = LayoutJob::default();
                job.wrap.max_width = iw;
                job.wrap.break_anywhere = true;
                job.append(
                    title,
                    0.0,
                    TextFormat {
                        font_id: font.clone(),
                        color: warn_title_color(th),
                        ..Default::default()
                    },
                );
                let title_g = ctx.fonts_mut(|f| f.layout_job(job));
                let detail_g = if detail.is_empty() {
                    None
                } else {
                    let txt: Vec<&str> = detail.iter().map(|d| d.trim()).collect();
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = iw;
                    job.wrap.break_anywhere = true;
                    job.append(
                        &txt.join("\n"),
                        0.0,
                        TextFormat {
                            font_id: font.clone(),
                            color: warn_detail_color(th),
                            line_height: Some(WARN_PITCH),
                            ..Default::default()
                        },
                    );
                    Some(ctx.fonts_mut(|f| f.layout_job(job)))
                };
                out.push(Laid::Warning {
                    icon,
                    title: title_g,
                    detail: detail_g,
                    flush: false,
                });
            }
            Segment::Hint { .. } => {}
            Segment::Text(range) => {
                let end = range.end.min(lines.len());
                let mut a = range.start.min(end);
                let mut b = end;
                while a < b && line_is_blank(&lines[a]) {
                    a += 1;
                }
                while b > a && line_is_blank(&lines[b - 1]) {
                    b -= 1;
                }
                if a == b {
                    continue;
                }
                let (job, box_chars) =
                    output_job(&lines[a..b], th, font, w, adapt, min_contrast, line_h);
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                out.push(Laid::Text { galley, box_chars });
            }
        }
    }
    if let Some(Laid::Warning { flush, .. }) = out.last_mut() {
        *flush = true;
    }
    out
}

/// Pinta caracteres de recuadro/bloque con geometría a celda completa.
fn paint_box_chars(ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2, boxes: &BoxChars) {
    if boxes.is_empty() {
        return;
    }
    let ppp = ui.ctx().pixels_per_point();
    // Ancho de un carácter normal (M) para casos de wrap.
    let char_w =
        galley.pos_from_cursor(CCursor::new(1)).min.x - galley.pos_from_cursor(CCursor::new(0)).min.x;
    for &(idx, glyph, color) in boxes {
        let a = galley.pos_from_cursor(CCursor::new(idx));
        let b = galley.pos_from_cursor(CCursor::new(idx + 1));
        // Si el salto de línea hace que x1 salte a la fila siguiente, usamos char_w.
        let same_row = (a.min.y - b.min.y).abs() < 0.5;
        let x0 = a.min.x;
        let x1 = if same_row { b.min.x } else { x0 + char_w.max(1.0) };
        let cell = Rect::from_min_max(
            pos2(origin.x + x0, origin.y + a.min.y),
            pos2(origin.x + x1, origin.y + a.max.y),
        );
        // Solo pintar si la celda intersecta el rect visible.
        if cell.intersects(ui.clip_rect()) {
            crate::boxdraw::paint_box(ui.painter(), cell, glyph, color, ppp);
        }
    }
}

/// Dibuja los segmentos ya medidos desde `origin` con ancho `w`. `card` es la
/// tarjeta completa: los separadores van de borde a borde y el aviso final
/// llega a sangre hasta su base. Devuelve `true` si se hizo clic en un trozo
/// de texto (para seleccionar el bloque).
#[allow(clippy::too_many_arguments)]
fn paint_structured(
    ui: &mut egui::Ui,
    th: &Theme,
    font: &FontId,
    laid: &[Laid],
    origin: egui::Pos2,
    w: f32,
    card: Rect,
    running: bool,
) -> bool {
    let mut clicked = false;
    let time = ui.ctx().input(|i| i.time);
    let mut y = origin.y;
    let x = origin.x;
    for seg in laid {
        let h = seg.height();
        let p = ui.painter().clone();
        match seg {
            Laid::Section { galley, separator } => {
                let mut ty = y + CARD_SEP_GAP;
                if *separator {
                    p.hline(
                        egui::Rangef::new(card.left() + 1.0, card.right() - 1.0),
                        y + CARD_SEP_GAP + 0.5,
                        Stroke::new(1.0, card_rule(th)),
                    );
                    ty += 1.0 + SECTION_RULE_GAP;
                }
                clicked |= selectable_galley(ui, pos2(x, ty), galley);
            }
            Laid::Grid {
                cells,
                cols,
                cell_w,
                row_h,
            } => {
                let mut ry = y;
                for (ri, row) in cells.chunks(*cols).enumerate() {
                    for (ci, (k, v)) in row.iter().enumerate() {
                        let cx = x + ci as f32 * (cell_w + KV_GAP);
                        let r = Rect::from_min_size(pos2(cx, ry), vec2(*cell_w, row_h[ri]));
                        p.rect(
                            r,
                            KV_RADIUS,
                            kv_fill(th),
                            Stroke::new(1.0, kv_border(th)),
                            StrokeKind::Inside,
                        );
                        clicked |= selectable_galley(ui, pos2(cx + KV_PAD, ry + KV_PAD), k);
                        clicked |= selectable_galley(
                            ui,
                            pos2(cx + KV_PAD, ry + KV_PAD + k.size().y + KV_LABEL_GAP),
                            v,
                        );
                    }
                    ry += row_h[ri] + KV_GAP;
                }
            }
            Laid::Items(items) => {
                let icon_font = FontId::new(font.size * 1.15, font.family.clone());
                let mut iy = y;
                for (status, g) in items {
                    let cy = iy + g.pos_from_cursor(CCursor::new(0)).center().y;
                    let (icono, color) = match status {
                        ItemStatus::Ok => ("✓", th.success()),
                        ItemStatus::Fail => ("✗", th.error()),
                        ItemStatus::Progress if running => {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(50));
                            ("◌", th.accent.gamma_multiply(pulse_alpha(time)))
                        }
                        ItemStatus::Progress => ("◌", th.faint()),
                    };
                    p.text(
                        pos2(x, cy),
                        Align2::LEFT_CENTER,
                        icono,
                        icon_font.clone(),
                        color,
                    );
                    clicked |= selectable_galley(ui, pos2(x + ITEM_ICON_W, iy), g);
                    iy += g.size().y;
                }
            }
            Laid::Warning {
                icon,
                title,
                detail,
                flush,
            } => {
                let base_x = if *flush {
                    x
                } else {
                    let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
                    p.rect(
                        r,
                        KV_RADIUS,
                        warn_bg(th),
                        Stroke::new(1.0, warn_line(th)),
                        StrokeKind::Inside,
                    );
                    x + WARN_PAD
                };
                if *flush {
                    let r = Rect::from_min_max(
                        pos2(card.left() + 1.0, y),
                        pos2(card.right() - 1.0, card.bottom() - 1.0),
                    );
                    let radio = (CARD_RADIUS - 1.0) as u8;
                    p.rect_filled(
                        r,
                        egui::CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: radio,
                            se: radio,
                        },
                        warn_bg(th),
                    );
                    p.hline(
                        egui::Rangef::new(r.left(), r.right()),
                        y + 0.5,
                        Stroke::new(1.0, warn_line(th)),
                    );
                }
                let indent = icon.size().x;
                p.galley(pos2(base_x, y + WARN_PAD), icon.clone(), th.warning());
                clicked |= selectable_galley(ui, pos2(base_x + indent, y + WARN_PAD), title);
                if let Some(d) = detail {
                    clicked |= selectable_galley(
                        ui,
                        pos2(base_x + indent, y + WARN_PAD + title.size().y + 4.0),
                        d,
                    );
                }
            }
            Laid::Text { galley, box_chars } => {
                let r = Rect::from_min_size(pos2(x, y), galley.size());
                let label = egui::Label::new(egui::WidgetText::from(galley.clone())).selectable(true);
                let resp = ui.put(r, label);
                paint_box_chars(ui, galley, r.min, box_chars);
                if resp.clicked() {
                    clicked = true;
                }
            }
        }
        y += h + laid_gap_after(seg);
    }
    clicked
}

/// Pie de sugerencia fuera de la tarjeta: borde discontinuo, el texto con sus
/// versiones coloreadas a la izquierda y el comando sugerido a la derecha. Al
/// hacer clic en el comando se escribe en la línea de comandos sin ejecutarlo.
#[allow(clippy::too_many_arguments)]
fn paint_hint(
    ui: &mut egui::Ui,
    th: &Theme,
    font: &FontId,
    id: Id,
    caja: Rect,
    text: &str,
    command: Option<&str>,
    events: &mut Vec<BlockEvent>,
) {
    const PAD: f32 = CARD_PAD_X;
    let p = ui.painter().clone();
    let borde = Stroke::new(1.0, mix(th.background, th.foreground, 0.15));
    let r = caja.shrink(0.5);
    let camino = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    p.extend(egui::Shape::dashed_line(&camino, borde, 4.0, 3.0));
    let cy = caja.center().y;
    let mut texto_right = caja.right() - PAD;
    if let Some(cmd) = command {
        let g = p.layout_no_wrap(cmd.to_string(), font.clone(), th.warning());
        let x0 = caja.right() - PAD - g.size().x;
        let area = Rect::from_min_max(
            pos2(x0 - 4.0, caja.top()),
            pos2(caja.right() - PAD + 4.0, caja.bottom()),
        );
        let resp = ui.interact(area, id.with("hint_cmd"), Sense::click());
        let top = cy - g.size().y / 2.0;
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            p.hline(
                egui::Rangef::new(x0, x0 + g.size().x),
                top + g.size().y,
                Stroke::new(1.0, th.warning()),
            );
        }
        p.galley(pos2(x0, top), g, th.warning());
        if resp.clicked() {
            events.push(BlockEvent::EscribirEntrada(cmd.to_string()));
        }
        texto_right = x0 - 16.0;
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = (texto_right - caja.left() - PAD).max(20.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    for (trozo, color) in hint_runs(text, th) {
        job.append(
            &trozo,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    }
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    p.galley(
        pos2(caja.left() + PAD, cy - galley.size().y / 2.0),
        galley,
        th.muted(),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_block(
    ui: &mut egui::Ui,
    th: &Theme,
    font: &FontId,
    small: &FontId,
    block: &mut Block,
    live: Option<&OutputBuffer>,
    index: usize,
    selected: bool,
    highlighted: bool,
    timestamps: bool,
    multi: bool,
    adapt: bool,
    min_contrast: f32,
    out_wrap: f32,
    line_h: f32,
    editor_cmd: &str,
    events: &mut Vec<BlockEvent>,
) -> Rect {
    let width = ui.available_width();
    let ctx = ui.ctx().clone();
    let running = live.is_some();
    let failed = block.failed();
    let collapsed = is_collapsed(block, live);
    let status = block_status(block, live, timestamps || (!collapsed && !failed), th);
    if running {
        // El punto que late necesita cuadros aunque el ratón esté quieto.
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    let out_g = match live {
        Some(buf) => cached_galley(
            &ctx,
            &mut block.cache,
            buf,
            th,
            font,
            out_wrap,
            adapt,
            min_contrast,
            line_h,
        ),
        None => cached_galley(
            &ctx,
            &mut block.cache,
            &block.output,
            th,
            font,
            out_wrap,
            adapt,
            min_contrast,
            line_h,
        ),
    };
    let out_empty = live
        .map(|b| b.is_empty())
        .unwrap_or_else(|| block.output.is_empty());
    let out_buf = live.unwrap_or(&block.output);
    let dropped = out_buf.dropped_lines()
        + crate::term::display_skip(out_buf.trimmed_lines().len());

    let inner_w = card_inner_width(width);
    // ¿Hay estructura? Sólo entonces aparece el botón de la cabecera.
    let segs = block
        .cache
        .as_ref()
        .map(|c| c.segments.clone())
        .unwrap_or_default();
    let has_struct = !collapsed && !out_empty && is_structured(&segs);
    let hint: Option<(String, Option<String>)> = if has_struct && !block.raw_view {
        segs.iter().rev().find_map(|s| match s {
            Segment::Hint { text, command } => Some((text.clone(), command.clone())),
            _ => None,
        })
    } else {
        None
    };
    let hint_h = if hint.is_some() { HINT_GAP + HINT_H } else { 0.0 };
    let toggle_label = if block.raw_view {
        "Vista estructurada"
    } else {
        "Texto original"
    };
    let toggle_w = if has_struct {
        ui.painter()
            .layout_no_wrap(toggle_label.to_string(), small.clone(), th.foreground)
            .size()
            .x
            + icons::GLYPH
            + TOGGLE_ICON_GAP
            + TOGGLE_PAD_X * 2.0
    } else {
        0.0
    };
    let reserve = {
        let p = ui.painter();
        status_reserve(&p, small, &status)
            + if has_struct { toggle_w + TOGGLE_GAP } else { 0.0 }
    };
    let header = card_header(&ctx, ui.painter(), th, font, small, block, inner_w, reserve);
    // Se mide todo antes de reservar el rect: el alto de la tarjeta y el
    // scroll dependen de ello.
    let laid: Option<Vec<Laid>> = if has_struct && !block.raw_view {
        Some(layout_structured(
            &ctx,
            ui.painter(),
            th,
            font,
            &segs,
            &out_buf.trimmed_lines()[crate::term::display_skip(out_buf.trimmed_lines().len())..],
            inner_w,
            adapt,
            min_contrast,
            line_h,
        ))
    } else {
        None
    };
    let out_h = laid
        .as_ref()
        .map(|l| laid_total_height(l))
        .unwrap_or_else(|| out_g.size().y);
    let banner_a_sangre = laid
        .as_ref()
        .map(|l| matches!(l.last(), Some(Laid::Warning { flush: true, .. })))
        .unwrap_or(false);
    let h = if collapsed {
        COLLAPSED_H
    } else {
        let mut h = CARD_PAD_Y + header.height();
        if dropped > 0 {
            h += small.size + 3.0;
        }
        if !out_empty {
            h += CARD_SEP_GAP * 2.0 + 1.0 + out_h;
        }
        h + if banner_a_sangre { 0.0 } else { CARD_PAD_Y }
    };
    let mut toggled = false;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h + hint_h), Sense::hover());
    // La tarjeta deja 8 px a cada lado dentro del ancho disponible.
    let card = Rect::from_min_max(
        pos2(rect.left() + CARD_MARGIN_X, rect.top()),
        pos2(rect.right() - CARD_MARGIN_X, rect.top() + h),
    );
    let id = Id::new(("block", ui.id(), index));
    let resp = ui.interact(card, id, Sense::click());
    let mut link_opened = false;

    if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let (fill, stroke) =
                card_style(th, selected, resp.hovered() && !running, failed, highlighted);
            let left = card.left() + CARD_PAD_X;
            let right = card.right() - CARD_PAD_X;
            if collapsed {
                // Pasado: fila plana sin fondo ni borde (salvo selección,
                // búsqueda o puntero encima): ✓ comando … duración.
                if selected || highlighted {
                    p.rect(card, CARD_RADIUS, fill, stroke, StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(card, CARD_RADIUS, fill);
                }
                let cy = card.center().y;
                let fila_right = right;
                let mut x = left;
                p.text(
                    pos2(x, cy),
                    Align2::LEFT_CENTER,
                    "✓",
                    font.clone(),
                    mix(th.success(), th.background, 0.15),
                );
                x += font.size + 8.0;
                let dur_w = p
                    .layout_no_wrap(status.text.clone(), small.clone(), th.faint())
                    .size()
                    .x;
                let cmd = truncate_right_text(
                    &p,
                    &block.command,
                    font,
                    th.muted(),
                    (fila_right - dur_w - 12.0 - x).max(40.0),
                );
                p.text(pos2(x, cy), Align2::LEFT_CENTER, cmd, font.clone(), th.muted());
                p.text(
                    pos2(fila_right, cy),
                    Align2::RIGHT_CENTER,
                    status.text,
                    small.clone(),
                    th.faint(),
                );
        } else {
            p.rect(card, CARD_RADIUS, fill, stroke, StrokeKind::Inside);
            let mut y = card.top() + CARD_PAD_Y;
            // Fila 1: `~/ruta · rama` a la izquierda, estado a la derecha.
            p.galley(pos2(left, y), header.row1.clone(), th.foreground);
            p.text(
                pos2(right, y),
                Align2::RIGHT_TOP,
                status.text.clone(),
                small.clone(),
                status.text_color,
            );
            let mut sx = right
                - p.layout_no_wrap(status.text.clone(), small.clone(), status.text_color)
                    .size()
                    .x;
            if let Some(c) = status.icon {
                sx -= ICON_GAP;
                let icon_w = p
                    .layout_no_wrap(c.to_string(), small.clone(), status.icon_color)
                    .size()
                    .x;
                p.text(
                    pos2(sx - icon_w, y),
                    Align2::LEFT_TOP,
                    c.to_string(),
                    small.clone(),
                    status.icon_color,
                );
                sx -= icon_w;
            }
            if status.pulse {
                let base = status.icon_color;
                let alpha = pulse_alpha(ctx.input(|i| i.time));
                let col = Color32::from_rgba_unmultiplied(
                    base.r(),
                    base.g(),
                    base.b(),
                    (alpha * 255.0).round() as u8,
                );
                p.circle_filled(
                    pos2(sx - STATUS_GAP - DOT_R, y + small.size * 0.5),
                    DOT_R,
                    col,
                );
                sx -= DOT_R * 2.0 + STATUS_GAP;
            }
            if has_struct {
                // Botón a la izquierda del estado: alterna texto original / estructurado.
                let g = p.layout_no_wrap(toggle_label.to_string(), small.clone(), th.foreground);
                let size = vec2(toggle_w, g.size().y + TOGGLE_PAD_Y);
                let r = Rect::from_min_size(
                    pos2(sx - TOGGLE_GAP - size.x, y + g.size().y / 2.0 - size.y / 2.0),
                    size,
                );
                let tresp = ui.interact(r, id.with("raw_toggle"), Sense::click());
                let hovered = tresp.hovered();
                let pressed = tresp.is_pointer_button_down_on();
                if hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let fill = if pressed {
                    mix(th.surface2(), th.foreground, 0.04)
                } else if hovered {
                    mix(th.surface2(), th.foreground, 0.14)
                } else {
                    mix(th.surface2(), th.foreground, 0.06)
                };
                let borde = mix(th.border(), th.foreground, if hovered { 0.30 } else { 0.18 });
                p.rect(r, 6.0, fill, Stroke::new(1.0, borde), StrokeKind::Inside);
                let icon_r = Rect::from_center_size(
                    pos2(r.left() + TOGGLE_PAD_X + icons::GLYPH / 2.0, r.center().y),
                    vec2(icons::GLYPH, icons::GLYPH),
                );
                if block.raw_view {
                    icons::layers(&p, icon_r, th.foreground);
                } else {
                    icons::terminal(&p, icon_r, th.foreground);
                }
                p.text(
                    pos2(icon_r.right() + TOGGLE_ICON_GAP, r.center().y),
                    Align2::LEFT_CENTER,
                    toggle_label,
                    small.clone(),
                    th.foreground,
                );
                if tresp.clicked() {
                    toggled = true;
                }
            }
            // Fila 2: `❯ comando`, con el comando bajo el prompt.
            let row2 = y + header.row1.size().y + HEADER_ROW_GAP;
            p.galley(pos2(left, row2), header.prompt.clone(), th.accent);
            p.galley(
                pos2(left, row2) + header.command_offset,
                header.command.clone(),
                th.foreground,
            );
            y = row2 + header.command.size().y;
            if dropped > 0 {
                y += 3.0;
                p.text(
                    pos2(left, y),
                    egui::Align2::LEFT_TOP,
                    format!("… {} líneas anteriores no se muestran", dropped),
                    small.clone(),
                    th.faint(),
                );
                y += small.size + 3.0;
            }
            if !out_empty {
                // Separador de borde a borde entre la cabecera y la salida,
                // con 10 px de aire a cada lado.
                y += CARD_SEP_GAP;
                p.hline(
                    egui::Rangef::new(card.left() + 1.0, card.right() - 1.0),
                    y + 0.5,
                    Stroke::new(1.0, card_rule(th)),
                );
                y += CARD_SEP_GAP + 1.0;
                if let Some(laid) = &laid {
                    if paint_structured(
                        ui,
                        th,
                        font,
                        laid,
                        pos2(left, y),
                        right - left,
                        card,
                        running,
                    ) && !toggled
                    {
                        events.push(BlockEvent::Select(index));
                    }
                } else {
                let out_rect = Rect::from_min_size(pos2(left, y), out_g.size());
            // ⌘+clic (Ctrl+clic en Windows) abre el enlace bajo el puntero; con
            // el enlace activo la salida no es seleccionable, para que el
            // clic no empiece una selección.
            // Primero probamos los enlaces OSC 8 (índices en el texto del galley),
            // y si no hay, caemos a la detección heurística de URLs/rutas.
            let empty_links: Vec<(Range<usize>, String)> = Vec::new();
            let osc8_links = block.cache.as_ref().map(|c| &c.osc8_links).unwrap_or(&empty_links);
            let hover_link = if ui.input(|i| i.modifiers.command) {
                ui.input(|i| i.pointer.hover_pos())
                    .filter(|p| out_rect.contains(*p))
                    .and_then(|p| {
                        let idx = out_g.cursor_from_pos(p - out_rect.min).index.0;
                        // Ajuste por cursor entre caracteres (igual que link_in_galley).
                        let mut idx_adj = idx;
                        if idx_adj > 0
                            && p.x - out_rect.min.x < out_g.pos_from_cursor(CCursor::new(idx_adj)).min.x
                        {
                            idx_adj -= 1;
                        }
                        // Buscar en enlaces OSC 8 primero.
                        osc8_links.iter().find_map(|(r, uri)| {
                            if r.contains(&idx_adj) {
                                Some((r.clone(), crate::links::LinkTarget::Url(uri.clone())))
                            } else {
                                None
                            }
                        })
                        // Fallback: detección heurística.
                        .or_else(|| {
                            link_in_galley(
                                &out_g,
                                p - out_rect.min,
                                std::path::Path::new(&block.cwd),
                            )
                        })
                    })
            } else {
                None
            };
            let mut label =
                egui::Label::new(egui::WidgetText::from(out_g.clone())).selectable(hover_link.is_none());
            if hover_link.is_some() {
                // Sin selección, la etiqueta sólo escucha el hover: con un
                // enlace bajo el puntero tiene que aceptar el clic.
                label = label.sense(Sense::click());
            }
            let lresp = ui.put(out_rect, label);
            // Pintar caracteres de recuadro/bloque con geometría a celda completa.
            if let Some(cache) = &block.cache {
                paint_box_chars(ui, &out_g, out_rect.min, &cache.box_chars);
            }
            if let Some((range, target)) = &hover_link {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                paint_link_underline(
                    ui.painter(),
                    &out_g,
                    out_rect.min,
                    range.clone(),
                    th.foreground,
                );
                if lresp.clicked_by(PointerButton::Primary) {
                    crate::links::open_link(target, std::path::Path::new(&block.cwd), editor_cmd);
                    link_opened = true;
                }
            }
            if lresp.clicked() && !link_opened && !toggled {
                events.push(BlockEvent::Select(index));
            }
                }
            ui.advance_cursor_after_rect(rect);
            }
        }

        }
    if let Some((texto, comando)) = &hint {
        if ui.is_rect_visible(rect) {
            let caja = Rect::from_min_size(
                pos2(card.left(), card.bottom() + HINT_GAP),
                vec2(card.width(), HINT_H),
            );
            paint_hint(ui, th, small, id, caja, texto, comando.as_deref(), events);
        }
    }
    if toggled {
        // El clic del botón no selecciona el bloque.
        block.raw_view = !block.raw_view;
        link_opened = true;
        ctx.request_repaint();
    }
    if live.is_none() {
        if resp.clicked() && !link_opened {
            events.push(BlockEvent::Select(index));
        }
        resp.context_menu(|ui| {
            ui.set_min_width(200.0);
            if ui.button("Copiar").clicked() {
                events.push(BlockEvent::CopyBoth(index));
                ui.close();
            }
            if ui.button("Copiar comando").clicked() {
                events.push(BlockEvent::CopyCommand(index));
                ui.close();
            }
            if ui.button("Copiar salida").clicked() {
                events.push(BlockEvent::CopyOutput(index));
                ui.close();
            }
            if ui.button("Copiar como Markdown").clicked() {
                events.push(BlockEvent::CopyMarkdown(index));
                ui.close();
            }
            ui.separator();
            if ui.button("Reingresar comando").clicked() {
                events.push(BlockEvent::Reinput(index));
                ui.close();
            }
            if ui.button("Volver a ejecutar comando").clicked() {
                events.push(BlockEvent::Rerun(index));
                ui.close();
            }
            if multi {
                ui.separator();
                if ui.button("Cerrar panel").clicked() {
                    events.push(BlockEvent::ClosePane);
                    ui.close();
                }
            }
        });
    }
    rect
}

/// Comando y salida de un bloque como bloque de código Markdown. La cerca usa
/// cuatro backticks cuando la salida contiene tres, para que no se corte antes
/// de tiempo. El salto final de la salida se descarta.
pub(crate) fn block_markdown(command: &str, output: &str) -> String {
    let fence = if output.contains("```") { "````" } else { "```" };
    let mut salida = output.trim_end_matches('\n').to_string();
    if !salida.is_empty() {
        salida.push('\n');
    }
    format!("{fence}sh\n$ {command}\n{salida}{fence}")
}

pub(crate) fn fmt_duration(secs: f64) -> String {
    if secs < 1.0 {
        format!("{:.0}ms", secs * 1000.0)
    } else if secs < 60.0 {
        format!("{secs:.1}s")
    } else {
        let m = (secs / 60.0).floor();
        format!("{}m {:.0}s", m, secs - m * 60.0)
    }
}

/// Keystrokes → bytes for a program running in the terminal.
pub fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    if m.command && !m.ctrl {
        return None;
    }
    if m.ctrl {
        let letter = match key {
            Key::A => b'a',
            Key::B => b'b',
            Key::C => b'c',
            Key::D => b'd',
            Key::E => b'e',
            Key::F => b'f',
            Key::G => b'g',
            Key::H => b'h',
            Key::I => b'i',
            Key::J => b'j',
            Key::K => b'k',
            Key::L => b'l',
            Key::M => b'm',
            Key::N => b'n',
            Key::O => b'o',
            Key::P => b'p',
            Key::Q => b'q',
            Key::R => b'r',
            Key::S => b's',
            Key::T => b't',
            Key::U => b'u',
            Key::V => b'v',
            Key::W => b'w',
            Key::X => b'x',
            Key::Y => b'y',
            Key::Z => b'z',
            Key::OpenBracket => return Some(vec![0x1b]),
            Key::Backslash => return Some(vec![0x1c]),
            Key::CloseBracket => return Some(vec![0x1d]),
            _ => 0,
        };
        if letter != 0 {
            return Some(vec![letter & 0x1f]);
        }
    }
    let arrow = |c: u8| -> Vec<u8> {
        if m.alt {
            vec![0x1b, b'[', b'1', b';', b'3', c]
        } else if app_cursor {
            vec![0x1b, b'O', c]
        } else {
            vec![0x1b, b'[', c]
        }
    };
    Some(match key {
        Key::Enter => b"\r".to_vec(),
        Key::Backspace => {
            if m.alt {
                vec![0x1b, 0x7f]
            } else {
                vec![0x7f]
            }
        }
        Key::Tab => {
            if m.shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        Key::Escape => vec![0x1b],
        Key::ArrowUp => arrow(b'A'),
        Key::ArrowDown => arrow(b'B'),
        Key::ArrowRight => arrow(b'C'),
        Key::ArrowLeft => arrow(b'D'),
        Key::Home => b"\x1b[H".to_vec(),
        Key::End => b"\x1b[F".to_vec(),
        Key::PageUp => b"\x1b[5~".to_vec(),
        Key::PageDown => b"\x1b[6~".to_vec(),
        Key::Delete => b"\x1b[3~".to_vec(),
        Key::Insert => b"\x1b[2~".to_vec(),
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        _ => return None,
    })
}

/// Send this frame's keyboard input to the running program.
fn forward_keys(app: &mut App, ui: &egui::Ui, id: PaneId) {
    let events = ui.input(|i| i.events.clone());
    let Some(pane) = app.panes.get_mut(&id) else {
        return;
    };
    let Some(shell) = pane.shell.as_mut() else {
        return;
    };
    let app_cursor = shell.screen.screen().application_cursor();
    let bracketed = shell.screen.screen().bracketed_paste();
    let mut typed = false;
    for e in events {
        match e {
            Event::Text(t) => {
                let cmdish = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                if !cmdish {
                    shell.write(t.as_bytes());
                    typed = true;
                }
            }
            Event::Paste(t) => {
                if bracketed {
                    shell.write(b"\x1b[200~");
                    shell.write(t.as_bytes());
                    shell.write(b"\x1b[201~");
                } else {
                    shell.write(t.as_bytes());
                }
                typed = true;
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if let Some(b) = key_bytes(key, modifiers, app_cursor) {
                    shell.write(&b);
                    typed = true;
                }
            }
            _ => {}
        }
    }
    if typed {
        pane.last_key = Some(std::time::Instant::now());
    }
}

fn cell_size(ui: &egui::Ui, font: &FontId, line_height: f32) -> Vec2 {
    ui.ctx()
        .fonts_mut(|f| vec2(f.glyph_width(font, 'M'), f.row_height(font) * line_height))
}

/// Rueda cruda de este cuadro (egui 0.37 no expone `raw_scroll_delta`):
/// devuelve (puntos con signo, viene de rueda discreta/página, hubo eventos).
/// Positivo = el contenido se mueve hacia abajo = rueda hacia arriba.
fn raw_wheel(ui: &egui::Ui) -> (f32, bool, bool) {
    let page = ui.max_rect().height();
    let mut pts = 0.0;
    let mut discrete = false;
    let mut had = false;
    ui.input(|i| {
        for e in &i.events {
            if let Event::MouseWheel { unit, delta, .. } = e {
                had = true;
                pts += match unit {
                    MouseWheelUnit::Point => delta.y,
                    MouseWheelUnit::Line => delta.y * 40.0, // line_scroll_speed nativo de egui
                    MouseWheelUnit::Page => delta.y * page,
                };
                discrete |= !matches!(unit, MouseWheelUnit::Point);
            }
        }
    });
    (pts, discrete, had)
}

/// Convierte la rueda en eventos de línea por panel: cada `cs.y` px es una
/// línea, con fracción acumulada, mínimo 1 por gesto discreto y máximo 5/cuadro.
fn wheel_lines(app: &mut App, id: PaneId, ui: &egui::Ui, cs_y: f32) -> (usize, bool, bool) {
    let (pts, discrete, had) = raw_wheel(ui);
    if !had {
        return (0, true, false);
    }
    let acc = app.wheel_accum.entry(id).or_insert(0.0);
    *acc += pts / cs_y.max(1.0);
    let up = *acc >= 0.0;
    let mut n = acc.abs().trunc() as usize;
    if n == 0 && (discrete || pts.abs() >= cs_y * 0.5) {
        n = 1; // un clic de rueda nunca se pierde
    }
    n = n.min(5);
    *acc -= if up { n as f32 } else { -(n as f32) };
    if (up && *acc < 0.0) || (!up && *acc > 0.0) {
        *acc = 0.0; // cambió de dirección
    }
    (n, up, true)
}

/// Que egui no desplace además ningún ScrollArea con esta misma rueda.
fn consume_wheel(ui: &egui::Ui) {
    // La rueda vive en `smooth_scroll_delta` (lo que lee ScrollArea) y en los
    // eventos; el pass_state sólo lleva scrolls explícitos, no se toca.
    ui.ctx().input_mut(|i| {
        i.smooth_scroll_delta = Vec2::ZERO;
        i.events.retain(|e| !matches!(e, Event::MouseWheel { .. }));
    });
}

/// Rueda y clics del panel bajo el puntero (puede no ser el enfocado).
/// `grid_rect` es el área de la grilla; `offset` va de su esquina a la celda 1,1.
fn forward_mouse(
    app: &mut App,
    ui: &egui::Ui,
    id: PaneId,
    grid_rect: Rect,
    offset: Vec2,
    cs: Vec2,
    allow_clicks: bool,
) {
    // Con un overlay abierto la rueda es del overlay (paleta, selectors...).
    if app.overlay != Overlay::None || app.find.is_some() {
        return;
    }
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    if !grid_rect.contains(pos) {
        // Al salir no reportamos nada; olvidamos la celda para que al volver
        // se emita un movimiento fresco aunque sea la misma.
        app.mouse_last_cell.remove(&id);
        return;
    }
    let Some(pane) = app.panes.get(&id) else {
        return;
    };
    let Some(shell) = pane.shell.as_ref() else {
        return;
    };
    let state = MouseState {
        mode: shell.stream.mouse_mode,
        sgr: shell.stream.mouse_sgr,
        in_alt: shell.stream.in_alt,
        alt_scroll: shell.stream.alt_scroll,
        app_cursor: shell.screen.screen().application_cursor(),
    };
    let wheel_on = state.mode.is_on() || (state.in_alt && state.alt_scroll);
    if !wheel_on && !(allow_clicks && state.mode.is_on()) {
        return;
    }

    let origin = grid_rect.min + offset;
    let cols = ((grid_rect.width() - offset.x) / cs.x).floor().max(1.0) as u16;
    let rows = ((grid_rect.height() - offset.y) / cs.y).floor().max(1.0) as u16;
    let cell = |p: egui::Pos2| -> (u16, u16) {
        let c = (((p.x - origin.x) / cs.x).floor().max(0.0) as u16 + 1).min(cols);
        let r = (((p.y - origin.y) / cs.y).floor().max(0.0) as u16 + 1).min(rows);
        (c, r)
    };

    if wheel_on {
        let (n, up, had) = wheel_lines(app, id, ui, cs.y);
        if had {
            consume_wheel(ui);
            if n > 0 {
                let one = wheel_bytes(state, up, cell(pos).0, cell(pos).1);
                if !one.is_empty() {
                    let mut bytes = Vec::with_capacity(one.len() * n);
                    for _ in 0..n {
                        bytes.extend_from_slice(&one);
                    }
                    if let Some(s) = app.panes.get_mut(&id).and_then(|p| p.shell.as_mut()) {
                        s.write(&bytes);
                    }
                }
            }
        }
    }

    // 1002/1003: reportar movimiento por celda. Claude Code (1003) hace
    // hit-testing con la posición del puntero; sin estos reportes el clic
    // llega pero no se asocia a ningún botón (p.ej. "Jump to bottom").
    // No hace falta request_repaint: egui ya repinta con PointerMoved
    // (InputState::wants_repaint_after → pointer.wants_repaint()).
    let motion_on = matches!(state.mode, MouseMode::ButtonEvent | MouseMode::AnyEvent);
    if allow_clicks && motion_on {
        let shift = ui.input(|i| i.modifiers.shift);
        let pressed = ui.input(|i| i.pointer.primary_down()).then_some(0u8);
        let mut last = app.mouse_last_cell.get(&id).copied();
        let mut bytes = Vec::new();

        // Antes de una presión: si la celda del clic difiere de la última
        // reportada, avisamos primero la posición SIN botón, para que el
        // programa sepa dónde está aunque el puntero se moviera este frame.
        for e in ui.input(|i| i.events.clone()) {
            if let Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: true,
                modifiers,
            } = e
            {
                if modifiers.shift || modifiers.command || !grid_rect.contains(p) {
                    continue; // Shift + clic selecciona texto; ⌘ + clic abre enlaces
                }
                let c = cell(p);
                if last != Some(c) {
                    bytes.extend_from_slice(&motion_bytes(state.mode, state.sgr, None, c.0, c.1));
                    last = Some(c);
                    app.mouse_last_cell.insert(id, c);
                }
            }
        }

        // Movimiento normal: sólo al cambiar de celda, nunca repetido.
        // "pressed" hace que el arrastre se reporte también en modo 1002.
        if !shift {
            let here = cell(pos);
            if last != Some(here) {
                bytes.extend_from_slice(&motion_bytes(
                    state.mode, state.sgr, pressed, here.0, here.1,
                ));
                app.mouse_last_cell.insert(id, here);
            }
        }

        if !bytes.is_empty() {
            if let Some(s) = app.panes.get_mut(&id).and_then(|p| p.shell.as_mut()) {
                s.write(&bytes);
            }
        }
    }

    if allow_clicks && state.mode.is_on() {
        let events = ui.input(|i| i.events.clone());
        let mut bytes = Vec::new();
        for e in events {
            if let Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            } = e
            {
                if modifiers.shift || modifiers.command {
                    continue; // Shift + clic selecciona texto, como iTerm; ⌘ + clic abre enlaces
                }
                if !grid_rect.contains(pos) {
                    continue;
                }
                let (c, r) = cell(pos);
                bytes.extend_from_slice(&encode_button(0, pressed, c, r, state.sgr));
            }
        }
        if !bytes.is_empty() {
            if let Some(s) = app.panes.get_mut(&id).and_then(|p| p.shell.as_mut()) {
                s.write(&bytes);
            }
        }
    }
}

/// A full-screen program (alternate screen): draw the terminal grid.
fn draw_grid(app: &mut App, ui: &mut egui::Ui, id: PaneId, rect: Rect, focused: bool) {
    let th = app.theme.clone();
    let font = app.font();
    let adapt = app.settings.adapt_colors;
    let min_contrast = app.settings.min_contrast;
    let separate_prompts = app.settings.separate_prompts;
    let cs = cell_size(ui, &font, app.settings.line_height);
    let line_h = cs.y;
    let inner = rect.shrink2(vec2(GRID_PAD_X, GRID_PAD_Y));
    let cols = (inner.width() / cs.x).floor().max(10.0) as u16;
    let rows = (inner.height() / cs.y).floor().max(2.0) as u16;
    if focused && app.overlay == Overlay::None {
        forward_keys(app, ui, id);
    }
    let editor_cmd = app.settings.editor_command.clone();
    let Some(pane) = app.panes.get_mut(&id) else {
        return;
    };
    let link_cwd = pane.cwd.clone();
    let Some(shell) = pane.shell.as_mut() else {
        return;
    };
    shell.resize(rows, cols);
    let screen = shell.screen.screen();
    let (srows, scols) = (screen.size().0.get(), screen.size().1.get());
    // Texto y segmentos de cada fila: se construyen con los mismos caracteres
    // que después se envían al galley, sin volver a recorrer la pantalla.
    let mut grid_lines: Vec<String> = Vec::with_capacity(srows as usize);
    let mut row_segs: Vec<Vec<GridSeg>> = Vec::with_capacity(srows as usize);
    let mut rows_have_bg: Vec<bool> = Vec::with_capacity(srows as usize);
    let mut hash = 0xcbf29ce484222325u64;
    // La firma incluye las posiciones, no sólo el texto: un cambio de scroll
    // o de altura de fila debe recalcular los prompts aunque el texto sea el
    // mismo. Así el caché nunca devuelve separadores de un cuadro anterior.
    for semilla in [srows as u64, scols as u64, line_h.to_bits() as u64] {
        hash = (hash ^ semilla.wrapping_mul(0x9e3779b97f4a7c15)).wrapping_mul(0x100000001b3);
    }
    for r in 0..srows {
        let mut c = 0;
        let mut row_text = String::with_capacity(scols as usize);
        let mut segs: Vec<GridSeg> = Vec::new();
        let mut has_bg = false;
        while c < scols {
            let Some(cell) = screen.cell(r, c) else { break };
            let style = vt_style(cell);
            has_bg |= cell_has_program_bg(cell, &th);
            let col0 = c;
            let mut cells: Vec<(String, bool)> = Vec::new();
            while c < scols {
                let Some(cell) = screen.cell(r, c) else { break };
                if vt_style(cell) != style {
                    break;
                }
                if !cell.is_wide_continuation() {
                    let s = cell.contents();
                    if s.is_empty() {
                        row_text.push(' ');
                    } else {
                        row_text.push_str(s);
                    }
                    cells.push((s.to_string(), cell.is_wide()));
                }
                c += 1;
            }
            segs.push(GridSeg {
                col0,
                col1: c,
                style,
                runs: crate::boxdraw::split_runs(col0, &cells),
            });
        }
        hash = (hash ^ (r as u64).wrapping_mul(0x9e3779b97f4a7c15)).wrapping_mul(0x100000001b3);
        for &b in row_text.as_bytes() {
            hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
        }
        hash = (hash ^ (has_bg as u64 + 1)).wrapping_mul(0x100000001b3);
        grid_lines.push(row_text);
        rows_have_bg.push(has_bg);
        row_segs.push(segs);
    }
    // La grilla cambia de cuadro en cuadro; la detección de prompts se
    // reutiliza mientras el contenido, las posiciones y el ancho sean los
    // mismos. O(filas) por cuadro, sin allocs grandes: una firma FNV y un Arc.
    type GridCache = (u64, u16, u16, Arc<Vec<Range<usize>>>);
    let cache_id = Id::new(("grid_prompt_separators", id));
    let cached: Option<GridCache> = ui.ctx().data(|d| d.get_temp::<GridCache>(cache_id));
    let prompts: Arc<Vec<Range<usize>>> = match cached {
        Some((v, c, r, ref prs)) if v == hash && c == cols && r == rows => prs.clone(),
        _ => {
            let prs = Arc::new(if separate_prompts {
                code_regions::detect_user_prompts(&grid_lines, &rows_have_bg)
            } else {
                Vec::new()
            });
            ui.ctx()
                .data_mut(|d| d.insert_temp(cache_id, (hash, cols, rows, prs.clone())));
            prs
        }
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, th.background);
    // Las filas miden exactamente `cs.y` (el texto lleva altura de fila
    // explícita), así que la geometría de fila sale de la celda.
    let row_rect = |li: usize| {
        (li < srows as usize).then(|| {
            Rect::from_min_size(
                pos2(inner.left(), inner.top() + li as f32 * cs.y),
                vec2(scols as f32 * cs.x, cs.y),
            )
        })
    };
    if separate_prompts && !prompts.is_empty() {
        let text_right = inner.left() + scols as f32 * cs.x;
        paint_prompt_separators(
            &painter,
            &th,
            &prompts,
            &grid_lines,
            &row_rect,
            cs.x,
            inner.left(),
            text_right,
        );
    }
    paint_grid_text(
        ui,
        &painter,
        &th,
        &font,
        (adapt, min_contrast),
        inner.min,
        cs,
        &row_segs,
    );
    // ⌘+clic sobre un enlace de la pantalla en vivo (también pantalla
    // alternativa): subrayado, mano y apertura; forward_mouse ignora esos clics.
    // Se resuelve por fila/columna de la celda, coherente con lo que se pinta.
    if ui.input(|i| i.modifiers.command) && app.overlay == Overlay::None {
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| inner.contains(*p));
        if let Some(p) = hover {
            let r = (((p.y - inner.top()) / cs.y) as u16).min(srows.saturating_sub(1));
            let col = (((p.x - inner.left()) / cs.x) as u16).min(scols.saturating_sub(1));
            // Celdas de la fila: (índice del primer carácter, columna, ancho).
            let mut cells: Vec<(usize, u16, u16)> = Vec::new();
            let mut nchars = 0usize;
            for c in 0..scols {
                let Some(cell) = screen.cell(r, c) else { break };
                if cell.is_wide_continuation() {
                    continue;
                }
                let w = if cell.is_wide() { 2 } else { 1 };
                cells.push((nchars, c, w));
                nchars += cell.contents().chars().count().max(1);
            }
            let hit = cells.iter().rev().find(|(_, c, _)| *c <= col).map(|c| c.0);
            let line = grid_lines.get(r as usize).map(String::as_str).unwrap_or("");
            if let Some((range, target)) =
                hit.and_then(|idx| link_at_index(line, idx, &link_cwd))
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let col_of = |ch: usize| cells.iter().rev().find(|c| c.0 <= ch).copied();
                if let (Some(a), Some(b)) = (col_of(range.start), col_of(range.end.saturating_sub(1)))
                {
                    let y = inner.top() + (r as f32 + 1.0) * cs.y - 1.0;
                    painter.hline(
                        inner.left() + a.1 as f32 * cs.x..=inner.left() + (b.1 + b.2) as f32 * cs.x,
                        y,
                        Stroke::new(1.0, th.foreground),
                    );
                }
                if ui.input(|i| i.pointer.primary_clicked()) {
                    crate::links::open_link(&target, &link_cwd, &editor_cmd);
                }
            }
        }
    }
    if !screen.hide_cursor() && focused {
        let (cr, cc) = screen.cursor_position();
        let p = pos2(inner.left() + cc as f32 * cs.x, inner.top() + cr as f32 * cs.y);
        painter.rect_filled(
            Rect::from_min_size(p, cs),
            0.0,
            mix(th.background, th.accent, 0.7),
        );
    }
}

/// Un tramo de celdas contiguas con el mismo estilo (columnas [col0, col1)).
struct GridSeg {
    col0: u16,
    col1: u16,
    style: Style,
    runs: Vec<crate::boxdraw::Run>,
}

/// Pinta la grilla celda a celda: fondos, texto en tramos ASCII anclados a su
/// columna exacta (`col * cs.x`), emojis/íconos centrados en sus columnas,
/// caracteres de recuadro como geometría a celda completa y subrayados. Así un
/// glifo de fuente de respaldo con otro ancho no corre lo que viene después.
#[allow(clippy::too_many_arguments)]
fn paint_grid_text(
    ui: &egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    font: &FontId,
    (adapt, min_contrast): (bool, f32),
    origin: egui::Pos2,
    cs: Vec2,
    rows: &[Vec<GridSeg>],
) {
    use crate::boxdraw::{RunKind, paint_box};
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    // 1) Fondos, para que ningún glifo desbordado quede tapado por el de al lado.
    for (r, segs) in rows.iter().enumerate() {
        let top = origin.y + r as f32 * cs.y;
        for seg in segs {
            let (_, bg) = cell_colors(th, &seg.style, adapt, min_contrast);
            if let Some(bg) = bg {
                let x0 = origin.x + seg.col0 as f32 * cs.x;
                let x1 = origin.x + seg.col1 as f32 * cs.x;
                painter.rect_filled(
                    Rect::from_min_max(pos2(snap(x0), snap(top)), pos2(snap(x1), snap(top + cs.y))),
                    0.0,
                    bg,
                );
            }
        }
    }
    // 2) Galleys de texto (un solo bloqueo de fuentes; egui cachea el layout).
    let mut texts: Vec<(egui::Pos2, Arc<egui::Galley>)> = Vec::new();
    ui.ctx().fonts_mut(|f| {
        for (r, segs) in rows.iter().enumerate() {
            let top = origin.y + r as f32 * cs.y;
            for seg in segs {
                let mut fmt = text_format(th, font, &seg.style, adapt, min_contrast, cs.y);
                fmt.background = Color32::TRANSPARENT;
                fmt.underline = Stroke::NONE;
                for run in &seg.runs {
                    let x = origin.x + run.col as f32 * cs.x;
                    match run.kind {
                        RunKind::Box(_) => {}
                        RunKind::Text => {
                            if run.text.bytes().all(|b| b == b' ') {
                                continue;
                            }
                            let g = f.layout_job(LayoutJob::single_section(
                                run.text.clone(),
                                fmt.clone(),
                            ));
                            texts.push((pos2(x, top), g));
                        }
                        RunKind::Glyph => {
                            let target = run.cols as f32 * cs.x;
                            let mut g = f.layout_job(LayoutJob::single_section(
                                run.text.clone(),
                                fmt.clone(),
                            ));
                            if g.size().x > target + 0.5 {
                                // Se pasa de sus columnas: se reduce para que quepa.
                                let mut small = fmt.clone();
                                small.font_id.size *= target / g.size().x;
                                g = f.layout_job(LayoutJob::single_section(
                                    run.text.clone(),
                                    small,
                                ));
                            }
                            let dx = ((target - g.size().x) * 0.5).max(0.0);
                            texts.push((pos2(x + dx, top), g));
                        }
                    }
                }
            }
        }
    });
    for (pos, g) in texts {
        painter.galley(pos, g, th.foreground);
    }
    // 3) Recuadros y subrayados.
    for (r, segs) in rows.iter().enumerate() {
        let top = origin.y + r as f32 * cs.y;
        for seg in segs {
            let (fg, _) = cell_colors(th, &seg.style, adapt, min_contrast);
            for run in &seg.runs {
                if let RunKind::Box(glyph) = run.kind {
                    let x = origin.x + run.col as f32 * cs.x;
                    paint_box(
                        painter,
                        Rect::from_min_size(pos2(x, top), vec2(cs.x, cs.y)),
                        glyph,
                        fg,
                        ppp,
                    );
                }
            }
            if seg.style.underline {
                let y = (top + cs.y * 0.5 + font.size * 0.45).min(top + cs.y - 1.0);
                let y = (y * ppp).floor() / ppp + 0.5 / ppp;
                painter.hline(
                    origin.x + seg.col0 as f32 * cs.x..=origin.x + seg.col1 as f32 * cs.x,
                    y,
                    Stroke::new(1.0, fg),
                );
            }
        }
    }
}

fn vt_style(cell: &vt100::Cell) -> Style {
    let conv = |c: vt100::Color| match c {
        vt100::Color::Default => None,
        vt100::Color::Idx(i) => Some(crate::term::TColor::Idx(i)),
        vt100::Color::Rgb(r, g, b) => Some(crate::term::TColor::Rgb(r, g, b)),
    };
    Style {
        fg: conv(cell.fgcolor()),
        bg: conv(cell.bgcolor()),
        bold: cell.bold(),
        dim: cell.dim(),
        italic: cell.italic(),
        underline: cell.underline(),
        inverse: cell.inverse(),
        link: None,
    }
}

/// Fondo explícito del programa (no el fondo del tema): marca la fila como
/// candidata a burbuja de mensaje del usuario.
fn cell_has_program_bg(cell: &vt100::Cell, th: &Theme) -> bool {
    let c = match cell.bgcolor() {
        vt100::Color::Default => return false,
        vt100::Color::Idx(i) => th.ansi[(i as usize) % th.ansi.len()],
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    };
    let bg = th.background;
    (c.r() as i16 - bg.r() as i16).abs()
        + (c.g() as i16 - bg.g() as i16).abs()
        + (c.b() as i16 - bg.b() as i16).abs()
        > 12
}

fn find_matches(app: &mut App, id: PaneId) -> Vec<usize> {
    let Some(f) = app.find.as_mut() else {
        return Vec::new();
    };
    let q = f.query.to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let Some(p) = app.panes.get(&id) else {
        return Vec::new();
    };
    p.blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            b.command.to_lowercase().contains(&q)
                || b.output.plain_text().to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

fn find_bar(app: &mut App, ui: &mut egui::Ui, rect: Rect, matches: &[usize], _id: PaneId) {
    let th = app.theme.clone();
    let p = ui.painter().clone();
    let font = app.ui_font(0.0);
    // Neovim: línea `/texto` con contador a la derecha, sin caja redondeada.
    p.rect_filled(rect, 0.0, th.surface());
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, th.border()),
    );
    let left = rect.left() + PAD_X;
    let cy = rect.center().y;
    let prompt_w = p
        .layout_no_wrap("/".to_string(), font.clone(), th.accent)
        .size()
        .x;
    p.text(
        pos2(left, cy),
        egui::Align2::LEFT_CENTER,
        "/",
        font.clone(),
        th.accent,
    );

    let mut close = false;
    let mut step: i32 = 0;

    // ↑ ↓ × como zonas planas (sin botones con borde).
    const BTN: f32 = 18.0;
    const GAP: f32 = 6.0;
    let btn_x = rect.right() - PAD_X - BTN / 2.0;
    let buttons = [
        (Id::new("find_prev"), "↑", btn_x - 2.0 * (BTN + GAP), -1i32),
        (Id::new("find_next"), "↓", btn_x - (BTN + GAP), 1i32),
        (Id::new("find_close"), "×", btn_x, 0i32),
    ];
    for (id, glyph, cx, dir) in buttons {
        let r = Rect::from_center_size(pos2(cx, cy), vec2(BTN, BTN));
        let resp = ui.interact(r, id, Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let col = if resp.hovered() {
            th.foreground
        } else {
            th.muted()
        };
        p.text(
            pos2(cx, cy),
            egui::Align2::CENTER_CENTER,
            glyph,
            font.clone(),
            col,
        );
        if resp.clicked() {
            if dir == 0 { close = true } else { step = dir }
        }
    }

    let counter = if matches.is_empty() {
        format!("[0/{}]", matches.len())
    } else {
        let cur = app
            .find
            .as_ref()
            .map(|f| f.current.min(matches.len() - 1) + 1)
            .unwrap_or(1);
        format!("[{cur}/{}]", matches.len())
    };
    let counter_right = btn_x - BTN / 2.0 - 10.0;
    let counter_w = p
        .layout_no_wrap(counter.clone(), font.clone(), th.muted())
        .size()
        .x;
    p.text(
        pos2(counter_right, cy),
        egui::Align2::RIGHT_CENTER,
        counter,
        font.clone(),
        th.muted(),
    );

    if let Some(f) = app.find.as_mut() {
        let edit_rect = Rect::from_min_max(
            pos2(left + prompt_w + 6.0, rect.top() + 2.0),
            pos2(
                (counter_right - counter_w - 10.0).max(left + prompt_w + 30.0),
                rect.bottom() - 2.0,
            ),
        );
        let te = egui::TextEdit::singleline(&mut f.query)
            .hint_text(
                egui::RichText::new("Buscar…")
                    .color(th.faint())
                    .font(font.clone()),
            )
            .font(font)
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY)
            .id(Id::new("find_query"));
        let r = ui.put(edit_rect, te);
        if !r.has_focus() && !r.lost_focus() && f.query.is_empty() {
            r.request_focus();
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            step = if ui.input(|i| i.modifiers.shift) {
                -1
            } else {
                1
            };
            r.request_focus();
        }
        let (next, prev) = ui.input_mut(|i| {
            (
                i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::G)),
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    Modifiers::COMMAND | Modifiers::SHIFT,
                    Key::G,
                )),
            )
        });
        if prev {
            step = -1;
        } else if next {
            step = 1;
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if step != 0 && !matches.is_empty() {
            let n = matches.len() as i32;
            f.current = (((f.current as i32 + step) % n + n) % n) as usize;
        }
    }
    if close {
        app.find = None;
        app.focus_input = true;
        return;
    }
    if step != 0 {
        if let (Some(f), Some(pane)) = (app.find.as_ref(), app.panes.get_mut(&_id)) {
            if let Some(&b) = matches.get(f.current) {
                pane.scroll_to_block = Some(b);
            }
        }
    }
}

/// Botón × de 22 px en la esquina superior derecha del panel, sólo cuando la
/// pestaña tiene más de un panel. Aparece al pasar el mouse por el panel.
/// `find_h` es la altura de la barra de búsqueda (⌘F): si está abierta, la ×
/// se dibuja debajo para no tapar su texto ni su propio botón de cierre.
fn pane_close_button(
    app: &mut App,
    ui: &mut egui::Ui,
    id: PaneId,
    rect: Rect,
    multi: bool,
    find_h: f32,
) {
    if !multi || !ui.rect_contains_pointer(rect) {
        return;
    }
    let th = app.theme.clone();
    let card = Rect::from_min_max(pos2(rect.left(), rect.top() + find_h), rect.max);
    let r = widgets::close_rect(card);
    let resp = ui
        .interact(r, Id::new(("pane_close", id)), Sense::click())
        .tip("Cerrar panel (⌘W)");
    widgets::paint_close(ui.painter(), r, &th, resp.hovered());
    if resp.clicked() {
        // Enfoca este panel y cierra ése, no el que estuviera enfocado antes.
        app.tabs[app.active].focused = id;
        let ctx = ui.ctx().clone();
        app.close_pane_id(id, &ctx);
    }
}

pub fn show_pane(app: &mut App, ui: &mut egui::Ui, id: PaneId, rect: Rect) {
    let focused = app.tabs[app.active].focused == id;
    let th = app.theme.clone();
    let font = app.font();
    let small = FontId::monospace((app.settings.font_size - 2.0).max(8.0));
    let multi = {
        let mut v = Vec::new();
        app.tabs[app.active].root.leaves(&mut v);
        v.len() > 1
    };

    // Click anywhere in a pane focuses it.
    let pressed_here = ui.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .map(|p| rect.contains(p))
                .unwrap_or(false)
    });
    if pressed_here && !focused && app.overlay == Overlay::None {
        app.tabs[app.active].focused = id;
        app.focus_input = true;
    }

    // Separadores finos entre paneles: la línea la dibuja el árbol de paneles
    // en app.rs; aquí marcamos el borde de cada panel enfocado/inactivo.
    if multi {
        let p = ui.painter();
        widgets::vsep(p, rect.right() - 0.5, rect.top(), rect.bottom(), &th);
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, th.border()),
        );
    }

    let Some(pane) = app.panes.get(&id) else {
        return;
    };
    if pane.in_alt_screen() {
        let cs = cell_size(ui, &font, app.settings.line_height);
        let sb_h = statusline_h(cs);
        // En pantalla completa: grilla y debajo sólo la statusline.
        let grid_rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - sb_h));
        forward_mouse(
            app,
            ui,
            id,
            grid_rect,
            vec2(GRID_PAD_X, GRID_PAD_Y),
            cs,
            true,
        );
        draw_grid(app, ui, id, grid_rect, focused);
        let sb_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - sb_h), rect.max);
        if focused {
            app.input_anchor = Some(sb_rect);
        }
        statusline(app, ui, id, sb_rect, focused, true);
        let content = Rect::from_min_max(rect.min, pos2(rect.right(), sb_rect.top()));
        dim(app, ui, content, focused, multi);
        pane_close_button(app, ui, id, rect, multi, 0.0);
        return;
    }

    let running = pane.is_running();
    let _compact = app.settings.compact_mode;
    let alive = pane.alive();
    let input_lines = pane.input.lines().count().max(1) + usize::from(pane.input.ends_with('\n'));
    let cs = cell_size(ui, &font, app.settings.line_height);
    let line_h = cs.y;
    let sb_h = statusline_h(cs);
    let status_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - sb_h), rect.max);
    // Orden vertical: bloques / línea de comandos / statusline (Neovim).
    let has_resume_notice = !running && pane.resume_notice.is_some();
    const RESUME_NOTICE_H: f32 = 30.0;
    let notice_h = if has_resume_notice {
        RESUME_NOTICE_H + 4.0
    } else {
        0.0
    };
    // El editor mide al menos la línea de texto más 4 px de aire arriba y abajo:
    // así el caret propio (1.1× la fuente) nunca toca la regla de arriba ni la
    // statusline, aunque la fila de celda sea más baja que la fuente.
    let caret_h = font.size * 1.1;
    let editor_h = (cs.y.max(caret_h + 8.0)) * input_lines.min(12) as f32;
    let input_h = if running {
        0.0
    } else {
        notice_h + CMD_GAP + editor_h + 2.0 * CMD_BOTTOM_PAD
    };
    let find_h = if focused && app.find.is_some() {
        36.0
    } else {
        0.0
    };

    let find_rect = Rect::from_min_size(rect.min, vec2(rect.width(), find_h));
    let input_top = status_rect.top() - input_h;
    let blocks_bottom = input_top - if running { RUNNING_BOTTOM_GAP } else { 0.0 };
    let blocks_rect = Rect::from_min_max(
        pos2(rect.left(), rect.top() + find_h),
        pos2(rect.right(), blocks_bottom),
    );
    let resume_notice_rect = if has_resume_notice {
        Some(Rect::from_min_max(
            pos2(rect.left() + PAD_X, input_top),
            pos2(rect.right() - PAD_X, input_top + RESUME_NOTICE_H),
        ))
    } else {
        None
    };
    let edit_rect = if running {
        None
    } else {
        Some(Rect::from_min_max(
            pos2(rect.left(), input_top + notice_h + CMD_GAP),
            pos2(rect.right(), status_rect.top()),
        ))
    };
    // El ancla se refresca cada cuadro, incluso si hay un comando en curso y
    // no se dibuja el editor; así los overlays nunca usan un rect viejo.
    if focused {
        app.input_anchor = Some(edit_rect.unwrap_or(status_rect));
        app.blocks_bottom = Some(blocks_bottom);
    }

    // Keep the pty sized to what is actually visible: the running block's
    // header and padding are not terminal rows. Programs that paint from the
    // bottom of the terminal (Claude Code, etc.) must fit above the statusline.
    let header_h = app
        .panes
        .get(&id)
        .and_then(|p| p.running.as_ref())
        .map(|b| {
            running_header_h(
                ui.painter(),
                ui.ctx(),
                &th,
                &font,
                &small,
                b,
                blocks_rect.width(),
            )
        })
        .unwrap_or(0.0);
    // Tarjeta completa del bloque en curso: padding, cabecera y el hueco que
    // deja la línea que separa la salida (ahí empieza la grilla del programa).
    let reserved_v = if running {
        2.0 * CARD_PAD_Y + header_h + CARD_SEP_GAP * 2.0 + 1.0
    } else {
        0.0
    };
    // Las columnas del pty son el ancho interior de la tarjeta: 8 de margen
    // más 14 de padding a cada lado, así la salida se envuelve justo ahí.
    let (rows, cols) = pty_size(blocks_rect, cs, reserved_v, CARD_TEXT_X);
    if let Some(s) = app.panes.get_mut(&id).and_then(|p| p.shell.as_mut()) {
        s.resize(rows, cols);
    }
    // Bloque en ejecución con grilla: el programa también puede pedir mouse
    // sin entrar en pantalla alternativa (htop, less con mouse, etc.).
    if running {
        let grid_top = (blocks_rect.bottom() - CARD_PAD_Y - rows as f32 * cs.y).max(
            (blocks_rect.top() + CARD_PAD_Y + header_h).min(blocks_rect.bottom() - cs.y),
        );
        forward_mouse(
            app,
            ui,
            id,
            blocks_rect,
            vec2(CARD_TEXT_X, grid_top - blocks_rect.top()),
            cs,
            true,
        );
    }

    let matches = if focused && app.find.is_some() {
        find_matches(app, id)
    } else {
        Vec::new()
    };
    if find_h > 0.0 {
        find_bar(app, ui, find_rect, &matches, id);
    }

    // ---------------------------------------------------------- blocks
    let timestamps = app.settings.show_block_timestamps;
    let adapt = app.settings.adapt_colors;
    let min_contrast = app.settings.min_contrast;
    let editor_cmd = app.settings.editor_command.clone();
    let mut events: Vec<BlockEvent> = Vec::new();
    {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(blocks_rect)
                .id_salt(("blocks_ui", id)),
        );
        child.set_clip_rect(blocks_rect.intersect(ui.clip_rect()));
        let pane = app.panes.get_mut(&id).unwrap();
        let stick = pane.scroll_to_bottom;
        let target = pane.scroll_to_block.take();
        let mut sa = egui::ScrollArea::vertical()
            .id_salt(("blocks", id))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .content_margin(0.0)
            .animated(false);
        // When everything fits, there is nothing to scroll.
        if pane.content_h > 0.0 && pane.content_h <= blocks_rect.height() {
            sa = sa.vertical_scroll_offset(0.0);
        }
        pane.scroll_to_bottom = false;
        sa.show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let n = pane.blocks.len();
            let total_h = ui.available_height();
            // Blocks sit on top of the input (pinned to the bottom).
            if pane.content_h < total_h && (pane.content_h > 0.0 || n == 0) {
                ui.add_space(total_h - pane.content_h);
            }
            if std::env::var("TS_DEBUG").is_ok() {
                eprintln!(
                    "after spacer cursor={} content_h={}",
                    ui.cursor().top(),
                    pane.content_h
                );
            }
            let mut used = 0.0;
            let selected = pane.selected_block;
            // Fila compacta del bloque anterior: decidid si el hueco entre
            // tarjetas es de 8 px o de 4 px (colapsadas seguidas).
            let mut prev_collapsed = false;
            for i in 0..n {
                let highlighted = matches.contains(&i);
                let collapsed = is_collapsed(&pane.blocks[i], None);
                if i > 0 {
                    let gap = card_gap(prev_collapsed, collapsed);
                    ui.add_space(gap);
                    used += gap;
                }
                let r = draw_block(
                    ui,
                    &th,
                    &font,
                    &small,
                    &mut pane.blocks[i],
                    None,
                    i,
                    selected == Some(i),
                    highlighted,
                    timestamps,
                    multi,
                    adapt,
                    min_contrast,
                    output_wrap(cols, cs.x),
                    line_h,
                    &editor_cmd,
                    &mut events,
                );
                used += r.height();
                prev_collapsed = collapsed;
                if target == Some(i) {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
                let restored_end = pane.blocks[i].restored
                    && pane.blocks.get(i + 1).map(|b| !b.restored).unwrap_or(true);
                if restored_end {
                    if let Some(at) = pane.restored_at {
                        let (lr, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                        let label = format!("Sesión restaurada · {}", at.format("%d/%m, %H:%M"));
                        let g = ui
                            .painter()
                            .layout_no_wrap(label, small.clone(), th.faint());
                        let cy = lr.center().y;
                        let gx = lr.center().x - g.size().x / 2.0;
                        ui.painter().hline(
                            egui::Rangef::new(lr.left() + PAD_X, gx - 10.0),
                            cy,
                            Stroke::new(1.0, th.border()),
                        );
                        ui.painter().hline(
                            egui::Rangef::new(gx + g.size().x + 10.0, lr.right() - PAD_X),
                            cy,
                            Stroke::new(1.0, th.border()),
                        );
                        ui.painter()
                            .galley(pos2(gx, cy - g.size().y / 2.0), g, th.faint());
                        used += 26.0;
                    }
                }
            }
            if let Some(mut rb) = pane.running.take() {
                let live = pane.shell.as_ref().and_then(|s| s.stream.current.as_ref());
                let empty = OutputBuffer::new();
                let r = draw_block(
                    ui,
                    &th,
                    &font,
                    &small,
                    &mut rb,
                    Some(live.unwrap_or(&empty)),
                    n,
                    false,
                    false,
                    timestamps,
                    multi,
                    adapt,
                    min_contrast,
                    output_wrap(cols, cs.x),
                    line_h,
                    &editor_cmd,
                    &mut events,
                );
                if n > 0 {
                    // El bloque en curso también se separa de la tarjeta de arriba.
                    let gap = card_gap(prev_collapsed, false);
                    ui.add_space(gap);
                    used += gap;
                }
                used += r.height();
                pane.running = Some(rb);
            }
            pane.content_h = used;
            if std::env::var("TS_DEBUG").is_ok() {
                eprintln!(
                    "total_h={total_h} used={used} cursor={:?} max={:?}",
                    ui.cursor().top(),
                    ui.max_rect()
                );
            }
            if stick {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            }
        });
    }

    for e in events {
        let Some(pane) = app.panes.get_mut(&id) else {
            break;
        };
        match e {
            BlockEvent::Select(i) => {
                pane.selected_block = if pane.selected_block == Some(i) {
                    None
                } else {
                    Some(i)
                };
                app.tabs[app.active].focused = id;
            }
            BlockEvent::CopyCommand(i) => {
                if let Some(b) = pane.blocks.get(i) {
                    ui.ctx().copy_text(b.command.clone());
                }
            }
            BlockEvent::CopyOutput(i) => {
                if let Some(b) = pane.blocks.get(i) {
                    ui.ctx().copy_text(b.output.plain_text());
                }
            }
            BlockEvent::CopyMarkdown(i) => {
                if let Some(b) = pane.blocks.get(i) {
                    ui.ctx()
                        .copy_text(block_markdown(&b.command, &b.output.plain_text()));
                }
            }
            BlockEvent::CopyBoth(i) => {
                if let Some(b) = pane.blocks.get(i) {
                    ui.ctx()
                        .copy_text(format!("{}\n{}", b.command, b.output.plain_text()));
                }
            }
            BlockEvent::Reinput(i) => {
                if let Some(b) = pane.blocks.get(i) {
                    pane.input = b.command.clone();
                    app.focus_input = true;
                    app.cursor_to_end = true;
                }
            }
            BlockEvent::EscribirEntrada(texto) => {
                pane.input = texto;
                app.focus_input = true;
                app.cursor_to_end = true;
            }
            BlockEvent::Rerun(i) => {
                if let Some(cmd) = pane.blocks.get(i).map(|b| b.command.clone()) {
                    pane.run(&cmd);
                    app.record_history(id, &cmd);
                }
            }
            BlockEvent::ClosePane => {
                let ctx = ui.ctx().clone();
                app.close_pane_id(id, &ctx);
            }
        }
    }

    // ---------------------------------------------------------- running / input
    // Aviso de reanudación (comando que se ejecutaba al cerrar la app).
    let mut notice_action: Option<(bool, String)> = None; // (rerun, cmd)
    if let Some(nr) = resume_notice_rect {
        if let Some(cmd) = app.panes.get(&id).and_then(|p| p.resume_notice.clone()) {
            ui.painter().rect_filled(nr, 0.0, th.surface());
            ui.painter()
                .rect_stroke(nr, 0.0, Stroke::new(1.0, th.border()), StrokeKind::Inside);
            let label = format!("Al cerrar se estaba ejecutando `{}`", cmd);
            let galley = ui.ctx().fonts_mut(|f| {
                f.layout_job(LayoutJob::simple_singleline(
                    label,
                    small.clone(),
                    th.muted(),
                ))
            });
            let text_x = nr.left() + 10.0;
            let text_y = nr.center().y - galley.size().y / 2.0;
            ui.painter()
                .galley(pos2(text_x, text_y), galley, th.muted());

            // Botón "Volver a ejecutar" a la derecha, y × para descartar.
            let btn_h = nr.height() - 10.0;
            let close_w = btn_h;
            let rerun_w = 120.0;
            let btn_y = nr.center().y - btn_h / 2.0;
            let close_rect = Rect::from_min_max(
                pos2(nr.right() - 8.0 - close_w, btn_y),
                pos2(nr.right() - 8.0, btn_y + btn_h),
            );
            let rerun_rect = Rect::from_min_max(
                pos2(close_rect.left() - 8.0 - rerun_w, btn_y),
                pos2(close_rect.left() - 8.0, btn_y + btn_h),
            );
            let rerun_resp = ui.put(rerun_rect, egui::Button::new("Volver a ejecutar").small());
            let close_resp = ui.put(close_rect, egui::Button::new("×").small());
            if rerun_resp.clicked() {
                notice_action = Some((true, cmd.clone()));
            } else if close_resp.clicked() {
                notice_action = Some((false, cmd.clone()));
            }
        }
    }
    if let Some((rerun, cmd)) = notice_action {
        if let Some(pane) = app.panes.get_mut(&id) {
            pane.resume_notice = None;
            if rerun {
                pane.run(&cmd);
                app.record_history(id, &cmd);
            }
        }
    }

    if running {
        if focused && app.overlay == Overlay::None && app.find.is_none() {
            forward_keys(app, ui, id);
        }
    } else if let Some(er) = edit_rect {
        input_area(app, ui, id, er, focused, alive);
    }

    // Statusline siempre abajo del todo, debajo de la línea de comandos.
    // Se registra DESPUÉS del TextEdit y de los bloques: ningún widget posterior
    // solapa su rect (la × está arriba a la derecha), así que gana el hit-test.
    statusline(app, ui, id, status_rect, focused, true);

    // Copy a selected block with ⌘C when no text is selected.
    if focused {
        let copy = ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)));
        if copy {
            if let Some(p) = app.panes.get(&id) {
                if let Some(b) = p.selected_block.and_then(|i| p.blocks.get(i)) {
                    let has_text_sel = ui.ctx().memory(|m| m.focused().is_some());
                    if !has_text_sel {
                        ui.ctx()
                            .copy_text(format!("{}\n{}", b.command, b.output.plain_text()));
                    }
                }
            }
        }
    }

    let content = Rect::from_min_max(rect.min, pos2(rect.right(), status_rect.top()));
    dim(app, ui, content, focused, multi);
    pane_close_button(app, ui, id, rect, multi, find_h);
}

fn dim(app: &App, ui: &egui::Ui, rect: Rect, focused: bool, multi: bool) {
    if multi && !focused && app.settings.dim_inactive_panes {
        let c = app.theme.background;
        ui.painter().rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 90),
        );
    }
}

/// Efecto de elegir un item de un selector, según el estado del panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusClick {
    /// Sin programa: `cd` / `git checkout` / `nvm use` en el shell.
    Picker,
    /// Con programa en curso: nueva pestaña en la carpeta elegida, o en la
    /// carpeta actual para aplicar `nvm use` sin interrumpir el programa.
    NewTab,
    /// Archivo con programa en curso: copiar la ruta al portapapeles.
    CopyPath,
    /// Rama con programa en curso: checkout en segundo plano.
    CheckoutBackground,
}

/// Decisión pura: qué hacer al elegir `kind` (is_dir sólo aplica a Dir).
pub(crate) fn statusline_click(kind: PickerKind, running: bool, is_dir: bool) -> StatusClick {
    if !running {
        return StatusClick::Picker;
    }
    match kind {
        PickerKind::Dir => {
            if is_dir {
                StatusClick::NewTab
            } else {
                StatusClick::CopyPath
            }
        }
        PickerKind::Branch => StatusClick::CheckoutBackground,
        PickerKind::Node => StatusClick::NewTab,
    }
}

/// Se pierde el clic si hay un overlay o una búsqueda abiertos (el popup está
/// por encima). Ningún segmento queda deshabilitado por el estado del programa.
pub(crate) fn statusline_can_click(
    _kind: PickerKind,
    _running: bool,
    overlay_open: bool,
    find_open: bool,
) -> bool {
    !overlay_open && !find_open
}

/// Los tooltips viven en una capa por encima de los popups: mientras haya un
/// selector abierto no se registran, para que no se dibujen sobre él.
fn picker_tooltips_off(app: &App) -> bool {
    matches!(
        app.overlay,
        Overlay::NodePicker { .. } | Overlay::DirPicker { .. } | Overlay::BranchPicker { .. }
    )
}

// --------------------------------------------------------- statusline lualine

/// Un segmento de la statusline: texto por piezas (para colores mixtos),
/// fuente, color de píldora (sólo si `sep == Sep::Pill`), icono y aire posterior.
struct StatusSeg {
    parts: Vec<(String, Color32)>,
    font: FontId,
    bg: Color32,
    fg: Color32,
    sep: Sep,
    gap_after: f32,
    icon: Option<PickerKind>,
    tip: &'static str,
}

impl StatusSeg {
    fn width(&self, p: &egui::Painter, cell: f32) -> f32 {
        let text_w: f32 = self
            .parts
            .iter()
            .map(|(t, _)| {
                p.layout_no_wrap(t.clone(), self.font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .sum();
        let icon_w = if self.icon.is_some() {
            cell.max(10.0) + STATUS_ICON_GAP
        } else {
            0.0
        };
        let pad = if self.sep == Sep::Pill {
            2.0 * widgets::STATUS_PILL_PAD_X
        } else {
            0.0
        };
        icon_w + text_w + pad
    }
}

/// Pinta los segmentos en `x0`. No hay flechas: el modo y la hora son píldoras
/// redondeadas del mismo color; el resto son icono + texto sobre el fondo de
/// la statusline. Devuelve los rects clickeables (iconos) en orden.
fn paint_status_segments(
    p: &egui::Painter,
    row: Rect,
    segs: &[StatusSeg],
    cell: f32,
    x0: f32,
    _base_bg: Color32,
    hover: Option<(egui::Pos2, Color32)>,
) -> Vec<(PickerKind, Rect, &'static str)> {
    let mid = row.center().y;
    let pill_h = (row.height() - 2.0 * widgets::STATUS_PILL_MARGIN_Y).max(4.0);
    let mut rects: Vec<Rect> = Vec::with_capacity(segs.len());
    let mut x = x0;
    for s in segs {
        let r = Rect::from_min_max(pos2(x, row.top()), pos2(x + s.width(p, cell), row.bottom()));
        rects.push(r);
        x = r.right() + s.gap_after;
    }
    let mut clickables = Vec::new();
    for (s, r) in segs.iter().zip(rects) {
        // Área clickeable: chip redondeado a la altura de las píldoras, con
        // aire a los lados. El realce se pinta ANTES del icono y el texto.
        let chip = status_hover_chip(r, mid, pill_h);
        if s.icon.is_some() {
            if let Some((pos, tint)) = hover {
                if chip.contains(pos) {
                    p.rect_filled(chip, widgets::STATUS_PILL_RADIUS, tint);
                }
            }
        }
        let pill = s.sep == Sep::Pill;
        let pad = if pill {
            widgets::STATUS_PILL_PAD_X
        } else {
            0.0
        };
        if pill {
            let pr = Rect::from_min_max(
                pos2(r.left(), mid - pill_h * 0.5),
                pos2(r.right(), mid + pill_h * 0.5),
            );
            p.rect_filled(pr, widgets::STATUS_PILL_RADIUS, s.bg);
        }
        let mut tx = r.left() + pad;
        if s.icon.is_some() {
            tx += cell.max(10.0) + STATUS_ICON_GAP;
        }
        for (text, color) in &s.parts {
            let g = p.layout_no_wrap(text.clone(), s.font.clone(), *color);
            p.galley(pos2(tx, mid - g.size().y * 0.5), g, *color);
            tx += p
                .layout_no_wrap(text.clone(), s.font.clone(), Color32::WHITE)
                .size()
                .x;
        }
        if let Some(kind) = s.icon {
            seg_icon(p, r, kind, s.fg, cell, pad);
            clickables.push((kind, chip, s.tip));
        }
    }
    clickables
}

/// Una ventana de límites lista para pintar: etiqueta, % (0-100) y textos.
struct LimitItem {
    label: &'static str,
    pct: f32,
    pct_text: String,
    reset: String,
}

const LIMIT_BAR_W: f32 = 56.0;
const LIMIT_BAR_H: f32 = 6.0;
/// Aire entre las piezas de una ventana y entre las dos ventanas.
const LIMIT_PART_GAP: f32 = 6.0;
const LIMIT_ITEM_GAP: f32 = 14.0;

fn limit_items(u: &crate::limits::Usage, now: chrono::DateTime<chrono::Local>) -> Vec<LimitItem> {
    [("5 h", u.five_hour, false), ("Sem", u.seven_day, true)]
        .into_iter()
        .filter_map(|(label, w, with_day)| {
            let w = w?;
            Some(LimitItem {
                label,
                pct: w.pct,
                pct_text: crate::limits::pct_text(&w),
                reset: crate::limits::reset_text(&w, now, with_day),
            })
        })
        .collect()
}

/// Piezas de texto de una ventana: etiqueta, % y reinicio (la barra va entre la 1ª y la 2ª).
fn limit_texts(it: &LimitItem) -> [&str; 3] {
    [it.label, &it.pct_text, &it.reset]
}

fn limits_width(p: &egui::Painter, items: &[LimitItem], font: &FontId) -> f32 {
    let w = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x;
    let sum: f32 = items
        .iter()
        .map(|it| {
            let [a, b, c] = limit_texts(it);
            let parts = if c.is_empty() { 2.0 } else { 3.0 };
            w(a) + LIMIT_BAR_W + w(b) + (if c.is_empty() { 0.0 } else { w(c) }) + parts * LIMIT_PART_GAP
        })
        .sum();
    sum + LIMIT_ITEM_GAP * items.len().saturating_sub(1) as f32
}

/// Pinta `5 h ▐barra▌ 16% ↺ 14:39   Sem …` con el estilo del texto de node.
fn paint_limits(
    p: &egui::Painter,
    r: Rect,
    items: &[LimitItem],
    font: &FontId,
    th: &Theme,
    c: &widgets::StatusColors,
) {
    let mid = r.center().y;
    let mut x = r.left();
    let text = |x: &mut f32, t: &str, color: Color32| {
        let g = p.layout_no_wrap(t.to_string(), font.clone(), color);
        let w = g.size().x;
        p.galley(pos2(*x, mid - g.size().y * 0.5), g, color);
        *x += w;
    };
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            x += LIMIT_ITEM_GAP;
        }
        let [label, pct, reset] = limit_texts(it);
        text(&mut x, label, c.c_fg);
        x += LIMIT_PART_GAP;
        let bar = Rect::from_min_size(pos2(x, mid - LIMIT_BAR_H * 0.5), vec2(LIMIT_BAR_W, LIMIT_BAR_H));
        p.rect_filled(bar, LIMIT_BAR_H * 0.5, th.border());
        let fill_w = (LIMIT_BAR_W * it.pct / 100.0).clamp(0.0, LIMIT_BAR_W);
        if fill_w > 0.0 {
            // Mínimo de una píldora para que un 1 % se vea.
            let fill = Rect::from_min_size(bar.min, vec2(fill_w.max(LIMIT_BAR_H), LIMIT_BAR_H));
            p.rect_filled(fill, LIMIT_BAR_H * 0.5, crate::limits::bar_color(th, it.pct));
        }
        x += LIMIT_BAR_W + LIMIT_PART_GAP;
        text(&mut x, pct, c.b_fg);
        if !reset.is_empty() {
            x += LIMIT_PART_GAP;
            text(&mut x, reset, c.c_fg);
        }
    }
}

/// Aire horizontal del realce de hover a cada lado del icono + texto
/// (menos de la mitad de `STATUS_SEG_GAP`, para no tocar al vecino).
const STATUS_HOVER_PAD_X: f32 = 6.0;

/// Rect del realce/área clickeable de un segmento: misma altura y centro que
/// las píldoras de modo y hora, ensanchado `STATUS_HOVER_PAD_X` a cada lado.
fn status_hover_chip(seg: Rect, mid: f32, pill_h: f32) -> Rect {
    Rect::from_min_max(
        pos2(seg.left() - STATUS_HOVER_PAD_X, mid - pill_h * 0.5),
        pos2(seg.right() + STATUS_HOVER_PAD_X, mid + pill_h * 0.5),
    )
}

/// Color del realce de hover de los segmentos clickeables.
fn status_hover_tint(th: &Theme) -> Color32 {
    if th.dark {
        Color32::from_white_alpha(24)
    } else {
        Color32::from_black_alpha(18)
    }
}

/// Icono painter dentro del padding izquierdo de un segmento (sin pisar el texto).
fn seg_icon(p: &egui::Painter, r: Rect, kind: PickerKind, color: Color32, cell: f32, pad: f32) {
    let size = cell.max(10.0);
    let icon = Rect::from_center_size(
        pos2(r.left() + pad + size * 0.5, r.center().y),
        vec2(size, size),
    );
    match kind {
        PickerKind::Node => icons::hexagon(p, icon, color),
        PickerKind::Dir => icons::folder(p, icon, color),
        PickerKind::Branch => icons::branch(p, icon, color),
    }
}

/// Modo de la sección A y su color, como en una statusline de Neovim.
fn mode_and_color(th: &Theme, app: &App, id: PaneId) -> (&'static str, Color32) {
    let pane = &app.panes[&id];
    if pane.in_alt_screen() {
        ("TERMINAL", th.ansi[5])
    } else if pane.is_running() {
        ("EJECUTANDO", th.ansi[3])
    } else if !pane.input.is_empty() {
        ("INSERT", th.ansi[2])
    } else {
        ("NORMAL", widgets::statusline_colors(th).mode_bg)
    }
}

/// Statusline de un panel: A modo, B rama/git, C ruta; a la derecha node y
/// hora. Reemplaza la fila de chips y conserva los anclajes de los popups.
fn statusline(
    app: &mut App,
    ui: &mut egui::Ui,
    id: PaneId,
    rect: Rect,
    focused: bool,
    interactive: bool,
) {
    let th = app.theme.clone();
    let c = widgets::statusline_colors(&th);
    let p = ui.painter().clone();
    let font = app.ui_font(0.0);
    let bold = app.ui_bold(0.0);

    // Colores del panel enfocado (incluso con su popup abierto); los paneles
    // inactivos van en c_bg/muted como una statusline inactiva de lualine.
    let active = focused && interactive;
    // Un programa en curso (también en pantalla completa) tiene el teclado,
    // pero la statusline sigue siendo clickeable: las decisiones de qué hacer
    // con cada selector se toman en `statusline_click`.
    let running = app
        .panes
        .get(&id)
        .map(|p| p.is_running() || p.in_alt_screen())
        .unwrap_or(false);
    let overlay_open = app.overlay != Overlay::None;
    let find_open = app.find.is_some();

    let cell = p
        .layout_no_wrap("M".to_string(), app.font(), Color32::WHITE)
        .size()
        .x;
    // 8 px de margen a cada lado: la statusline no se pega al separador del
    // panel. Línea superior 1 px en TODOS los paneles.
    p.rect_filled(rect, 0.0, c.c_bg);
    let row = Rect::from_min_max(
        pos2(rect.left() + STATUS_MARGIN_X, rect.top()),
        pos2(rect.right() - STATUS_MARGIN_X, rect.bottom()),
    );

    let (cwd, branch, node, git_status) = {
        let pane = &app.panes[&id];
        (
            short_path(&pane.cwd_string()),
            pane.git_branch.clone(),
            pane.node_version.clone(),
            pane.git_status,
        )
    };
    let path = context::short_chip_path(&cwd);

    if !active {
        // lualine inactive: sólo icono de carpeta + ruta, en muted sobre c_bg.
        let max = (row.width() - cell).max(cell + 12.0);
        let path = widgets::truncate_left(&p, &path, font.clone(), c.c_fg, max);
        let seg = StatusSeg {
            parts: vec![(path, c.c_fg)],
            font: font.clone(),
            bg: c.c_bg,
            fg: c.c_fg,
            sep: Sep::None,
            gap_after: 0.0,
            icon: Some(PickerKind::Dir),
            tip: "Cambiar directorio",
        };
        // Sólo el directorio es clickeable aquí; mismo realce que el panel activo.
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| statusline_can_click(PickerKind::Dir, running, overlay_open, find_open))
            .map(|pos| (pos, status_hover_tint(&th)));
        let clickables = paint_status_segments(&p, row, &[seg], cell, row.left(), c.c_bg, hover);
        // La regla va encima de todo el ancho, también de los segmentos.
        p.hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0, th.border()),
        );
        // Los paneles inactivos también pueden abrir el selector de directorio.
        for (kind, r, tip_text) in clickables {
            let clickable = kind == PickerKind::Dir
                && statusline_can_click(kind, running, overlay_open, find_open);
            if clickable
                && ui
                    .input(|i| i.pointer.hover_pos())
                    .map(|pos| r.contains(pos))
                    .unwrap_or(false)
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let resp = ui.interact(r, Id::new(("statusline", id, kind)), Sense::click());
            if clickable && resp.clicked() {
                // `pressed_here` ya enfocó este panel antes de este cuadro.
                context::open_statusline_picker(app, ui.ctx(), kind);
            }
            if !picker_tooltips_off(app) {
                resp.tip_beside(tip_text);
            }
            app.chip_anchors.insert(kind, r);
        }
        return;
    }

    let (mode_text, mode_color) = mode_and_color(&th, app, id);
    let mode_fg = widgets::readable_on(mode_color, th.background);

    let measure = |text: &str, f: &FontId| {
        p.layout_no_wrap(text.to_string(), f.clone(), Color32::WHITE)
            .size()
            .x
    };
    let gap = STATUS_SEG_GAP;
    let icon_w = cell.max(10.0) + STATUS_ICON_GAP;
    let pill_pad = widgets::STATUS_PILL_PAD_X;
    let mode_w = 2.0 * pill_pad + measure(mode_text, &bold);
    let branch_w = if branch.is_empty() {
        0.0
    } else {
        icon_w + measure(&branch, &font)
    };
    let mut git_parts: Vec<(String, Color32)> = Vec::new();
    if let Some(gs) = git_status {
        if gs.files_changed > 0 || gs.insertions > 0 || gs.deletions > 0 {
            git_parts.push((format!("+{}", gs.insertions), th.success()));
            git_parts.push((format!(" ~{}", gs.files_changed), th.ansi[3]));
            git_parts.push((format!(" -{}", gs.deletions), th.error()));
        }
    }
    let git_w = git_parts
        .iter()
        .map(|(t, _)| measure(t, &font))
        .sum::<f32>();
    let ver = node.trim_start_matches('v');
    let node_text = if ver.is_empty() {
        String::new()
    } else {
        format!("v{ver}")
    };
    let node_w = if node_text.is_empty() {
        0.0
    } else {
        icon_w + measure(&node_text, &font)
    };
    let time = chrono::Local::now().format("%H:%M").to_string();
    let time_w = 2.0 * pill_pad + measure(&time, &bold);
    let path_min = icon_w + measure("…", &font) + 8.0;
    // Límites del plan de Claude (sólo en el panel enfocado, antes de node).
    let now = chrono::Local::now();
    let limits = if app.settings.claude_limits { app.limits.usage.clone() } else { None }
        .map(|u| limit_items(&u, now))
        .filter(|v| !v.is_empty());
    let limits_w = limits.as_ref().map_or(0.0, |v| limits_width(&p, v, &font));

    // Anchos de los grupos de la derecha: node y hora con 16 px entre ellos.
    let right_total = |show_limits: bool, show_node: bool, show_time: bool| -> f32 {
        (if show_limits {
            limits_w + if show_node || show_time { gap } else { 0.0 }
        } else {
            0.0
        }) + (if show_node {
            node_w + if show_time { gap } else { 0.0 }
        } else {
            0.0
        }) + if show_time { time_w } else { 0.0 }
    };
    // Prioridad: modo > rama > ruta > node > hora > límites. Antes de truncar
    // la rama se esconden límites, hora, node y el diff de git; el modo nunca se toca.
    let recalc = |has_branch: bool,
                  show_git: bool,
                  show_limits: bool,
                  show_node: bool,
                  show_time: bool|
     -> f32 {
        mode_w
            + gap
            + if has_branch { branch_w + gap } else { 0.0 }
            + if show_git { git_w + gap } else { 0.0 }
            + path_min
            + gap
            + right_total(show_limits, show_node, show_time)
    };
    let has_branch = !branch.is_empty();
    let mut show_time = true;
    let mut show_node = node_w > 0.0;
    let mut show_git = git_w > 0.0;
    let mut show_limits = limits_w > 0.0;
    let mut total = recalc(has_branch, show_git, show_limits, show_node, show_time);
    if total > row.width() {
        show_limits = false;
        total = recalc(has_branch, show_git, show_limits, show_node, show_time);
    }
    if total > row.width() {
        show_time = false;
        total = recalc(has_branch, show_git, show_limits, show_node, show_time);
    }
    if total > row.width() {
        show_node = false;
        total = recalc(has_branch, show_git, show_limits, show_node, show_time);
    }
    if total > row.width() {
        show_git = false;
        total = recalc(has_branch, show_git, show_limits, show_node, show_time);
    }

    let mut branch_disp = branch.clone();
    let mut bw = branch_w;
    if total > row.width() {
        let others = recalc(false, show_git, show_limits, show_node, show_time);
        let budget = ((row.width() - others - gap).max(icon_w + 12.0) - icon_w).max(0.0);
        branch_disp = truncate_right_text(&p, &branch, &font, c.b_fg, budget);
        bw = icon_w + measure(&branch_disp, &font);
    }
    let left_before_path = mode_w
        + gap
        + if has_branch { bw + gap } else { 0.0 }
        + if show_git { git_w + gap } else { 0.0 };
    let path_budget =
        (row.width() - left_before_path - gap - right_total(show_limits, show_node, show_time))
            .max(path_min);
    let path_disp = widgets::truncate_left(
        &p,
        &path,
        font.clone(),
        c.c_fg,
        (path_budget - icon_w).max(0.0),
    );

    let mut left: Vec<StatusSeg> = Vec::new();
    left.push(StatusSeg {
        parts: vec![(mode_text.to_string(), mode_fg)],
        font: bold.clone(),
        bg: mode_color,
        fg: mode_fg,
        sep: Sep::Pill,
        gap_after: gap,
        icon: None,
        tip: "",
    });
    if has_branch {
        left.push(StatusSeg {
            parts: vec![(branch_disp, c.b_fg)],
            font: font.clone(),
            bg: c.b_bg,
            fg: c.b_fg,
            sep: Sep::None,
            gap_after: gap,
            icon: Some(PickerKind::Branch),
            tip: "Cambiar rama",
        });
    }
    if show_git {
        left.push(StatusSeg {
            parts: git_parts,
            font: font.clone(),
            bg: c.b_bg,
            fg: c.b_fg,
            sep: Sep::None,
            gap_after: gap,
            icon: None,
            tip: "",
        });
    }
    left.push(StatusSeg {
        parts: vec![(path_disp, c.c_fg)],
        font: font.clone(),
        bg: c.c_bg,
        fg: c.c_fg,
        sep: Sep::None,
        gap_after: 0.0,
        icon: Some(PickerKind::Dir),
        tip: "Cambiar directorio",
    });

    let mut right: Vec<StatusSeg> = Vec::new();
    if show_node {
        right.push(StatusSeg {
            parts: vec![(node_text, c.b_fg)],
            font: font.clone(),
            bg: c.b_bg,
            fg: c.b_fg,
            sep: Sep::None,
            gap_after: if show_time { gap } else { 0.0 },
            icon: Some(PickerKind::Node),
            tip: "Cambiar versión de Node",
        });
    }
    // La hora va en un pill neutro, como la carpeta: el color del modo queda
    // sólo para el modo, que es lo que indica dónde está la atención.
    if show_time {
        right.push(StatusSeg {
            parts: vec![(time, c.c_fg)],
            font: bold.clone(),
            bg: c.c_bg,
            fg: c.c_fg,
            sep: Sep::Pill,
            gap_after: 0.0,
            icon: None,
            tip: "",
        });
    }
    let limits = limits.filter(|_| show_limits);
    let lim_w = limits.as_ref().map_or(0.0, |_| limits_w + if right.is_empty() { 0.0 } else { gap });
    let right_w: f32 = right.iter().map(|s| s.width(&p, cell) + s.gap_after).sum::<f32>() + lim_w;
    let rx = row.right() - right_w;
    // El realce de hover lo pinta paint_status_segments debajo del contenido.
    // statusline_can_click no distingue segmentos: basta con el del directorio.
    let hover = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|_| statusline_can_click(PickerKind::Dir, running, overlay_open, find_open))
        .map(|pos| (pos, status_hover_tint(&th)));
    let mut clickables = paint_status_segments(&p, row, &left, cell, row.left(), c.c_bg, hover);
    clickables.extend(paint_status_segments(&p, row, &right, cell, rx + lim_w, c.c_bg, hover));
    if let Some(items) = &limits {
        let r = Rect::from_min_size(pos2(rx, row.top()), vec2(limits_w, row.height()));
        paint_limits(&p, r, items, &font, &th, &c);
        if !picker_tooltips_off(app) {
            if let Some(u) = &app.limits.usage {
                let age = app.limits.fetched_at.map(|t| t.elapsed()).unwrap_or_default();
                let tip = crate::limits::tooltip(u, app.limits.stale, age, now);
                ui.interact(r, Id::new(("statusline-limits", id)), Sense::hover()).tip(tip);
            }
        }
    }
    // ---------------------------------------------------- clics / anclas
    let mut clicks: Vec<PickerKind> = Vec::new();
    for (kind, r, tip_text) in clickables {
        let clickable = statusline_can_click(kind, running, overlay_open, find_open);
        if active
            && clickable
            && ui
                .input(|i| i.pointer.hover_pos())
                .map(|pos| r.contains(pos))
                .unwrap_or(false)
        {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        // Id estable por panel y segmento: el hit-test sobrevive a los cuadros.
        let resp = ui.interact(r, Id::new(("statusline", id, kind)), Sense::click());
        if clickable && resp.clicked() {
            clicks.push(kind);
        }
        if !picker_tooltips_off(app) {
            resp.tip_beside(tip_text);
        }
        if focused && interactive {
            app.chip_anchors.insert(kind, r);
        }
    }
    // Regla superior a todo el ancho, por encima de segmentos y realces.
    p.hline(
        rect.x_range(),
        rect.top() + 0.5,
        Stroke::new(1.0, th.border()),
    );
    // Aviso breve de un checkout en segundo plano que falló (4 s).
    if let Some(msg) = context::statusline_notice(ui.ctx(), id) {
        p.rect_filled(row, 0.0, c.c_bg);
        p.text(
            pos2(row.left() + cell, row.center().y),
            Align2::LEFT_CENTER,
            format!("⚠ {msg}"),
            font.clone(),
            th.error(),
        );
    }
    for kind in clicks {
        context::open_statusline_picker(app, ui.ctx(), kind);
    }
}

/// Layouter del editor de comandos: resalta la primera palabra de cada
/// comando (si existe, verde de éxito y negrita), flags, cadenas y operadores.
/// El resultado se memoiza por texto para no retokenizar en cada cuadro.
fn input_layouter(
    th: Theme,
    font: FontId,
    cwd: std::path::PathBuf,
) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<egui::Galley> {
    let bold = crate::fonts::mono_bold(font.size);
    let flag_color = mix(th.muted(), th.ansi[6], 0.45);
    let string_color = mix(th.foreground, th.ansi[3], 0.8);
    let mut cache: (String, Vec<(Range<usize>, crate::cmdcheck::Kind)>) =
        (String::new(), Vec::new());
    move |ui, buf, wrap_width| {
        let text = buf.as_str();
        if cache.0 != text {
            cache.0 = text.to_string();
            cache.1 = crate::cmdcheck::highlight_in(text, &cwd);
        }
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        if cache.1.is_empty() {
            job.append(
                "",
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: th.foreground,
                    ..Default::default()
                },
            );
        }
        for (range, kind) in &cache.1 {
            let (color, font_id) = match kind {
                crate::cmdcheck::Kind::Command => (th.success(), bold.clone()),
                crate::cmdcheck::Kind::CommandMissing => (th.foreground, font.clone()),
                crate::cmdcheck::Kind::Flag => (flag_color, font.clone()),
                crate::cmdcheck::Kind::String => (string_color, font.clone()),
                crate::cmdcheck::Kind::Operator => (th.accent, font.clone()),
                crate::cmdcheck::Kind::Plain => (th.foreground, font.clone()),
            };
            job.append(
                &text[range.clone()],
                0.0,
                TextFormat {
                    font_id,
                    color,
                    ..Default::default()
                },
            );
        }
        ui.fonts_mut(|f| f.layout_job(job))
    }
}

fn input_area(
    app: &mut App,
    ui: &mut egui::Ui,
    id: PaneId,
    rect: Rect,
    focused: bool,
    alive: bool,
) {
    let th = app.theme.clone();
    let font = app.font();
    if focused {
        crate::cmdcheck::refresh_if_stale();
    }
    // Cmdline de Neovim: misma regla de 1 px que la statusline, en TODOS los
    // paneles con input (activo o inactivo).
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        Stroke::new(1.0, th.border()),
    );
    // Cmdline de Neovim: prefijo en acento y texto sin caja ni fondo.
    let prompt_x = rect.left() + PAD_X;
    let prompt = "❯ ";
    let prompt_w = ui
        .painter()
        .layout_no_wrap(prompt.to_string(), font.clone(), th.accent)
        .size()
        .x;
    let spawn_error = app.panes[&id].spawn_error.clone();
    let y = rect.top() + 2.0;

    if let Some(err) = spawn_error {
        ui.painter().text(
            pos2(rect.left() + PAD_X, y),
            egui::Align2::LEFT_TOP,
            format!("No se pudo iniciar el intérprete: {err}"),
            font.clone(),
            th.error(),
        );
        return;
    }
    if !alive {
        let notice = if app.settings.close_on_exit {
            "La sesión terminó. Presiona Enter para iniciar una nueva sesión."
        } else {
            "El intérprete terminó · Enter para reiniciar"
        };
        ui.painter().text(
            pos2(rect.left() + PAD_X, y),
            egui::Align2::LEFT_TOP,
            notice,
            font.clone(),
            th.muted(),
        );
        if focused
            && app.overlay == Overlay::None
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
        {
            app.do_action(Action::RestartSession, &ui.ctx().clone());
        }
        return;
    }

    let edit_id = Id::new(("input", id));
    let overlay_ok = matches!(
        app.overlay,
        Overlay::None | Overlay::History { .. } | Overlay::Completions { .. }
    );
    let kb = focused && overlay_ok && app.find.is_none();
    let suggestion: Option<String> = if app.settings.autosuggestions {
        app.history
            .suggest(&app.panes[&id].input, app.settings.import_shell_history)
            .map(|s| s.to_string())
    } else {
        None
    };
    let cursor_at_end = egui::TextEdit::load_state(ui.ctx(), edit_id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| r.primary.index.0 >= app.panes[&id].input.chars().count())
        .unwrap_or(true);

    // Keys the input handles before the editor sees them.
    if kb {
        let ctx = ui.ctx().clone();
        let mut run: Option<String> = None;
        let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        // Historial y autocompletado: mismas teclas extra que el resto de
        // flotantes (Re Pág, Ctrl+P/N, Shift+Tab, Cmd+↑/↓, Inicio/Fin).
        let list_mode = matches!(app.overlay, Overlay::History { .. } | Overlay::Completions { .. });
        let extra_step = if list_mode {
            crate::listnav::read_extra(&ctx, app.panes[&id].input.is_empty())
        } else {
            None
        };
        let up = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
        let down = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        let esc = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let tab = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
        let ctrl_c = ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::C));
        let ctrl_l = ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::L));
        let accept_sugg = suggestion.is_some()
            && cursor_at_end
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::ArrowRight)
                    || i.consume_key(Modifiers::CTRL, Key::F)
                    || i.consume_key(Modifiers::NONE, Key::End)
            });

        let input_now = app.panes[&id].input.clone();
        match &mut app.overlay {
            Overlay::History { selected, .. } => {
                let n = app.history.search(&input_now, app.settings.import_shell_history).len();
                let step = extra_step.or(if up {
                    Some(crate::listnav::Step::Up)
                } else if down {
                    Some(crate::listnav::Step::Down)
                } else {
                    None
                });
                if let Some(step) = step {
                    // Lo más nuevo (selected = 0) está abajo: se invierte el
                    // índice para que ↑ suba en pantalla.
                    let page = crate::listnav::page_rows(&ctx);
                    crate::listnav::disarm_hover(&ctx);
                    let visual = n.saturating_sub(1).saturating_sub(*selected);
                    let visual = crate::listnav::step_selection(visual, n, step, page);
                    *selected = n.saturating_sub(1).saturating_sub(visual);
                }
                let sel = *selected;
                if esc {
                    app.overlay = Overlay::None;
                } else if enter || tab {
                    if let Some(e) = app.history.search(&input_now, app.settings.import_shell_history).get(sel) {
                        let c = e.command.clone();
                        app.panes.get_mut(&id).unwrap().input = c;
                        app.cursor_to_end = true;
                    }
                    app.overlay = Overlay::None;
                }
            }
            Overlay::Completions {
                items,
                selected,
                replace_from,
            } => {
                let step = extra_step.or(if up {
                    Some(crate::listnav::Step::Up)
                } else if down {
                    Some(crate::listnav::Step::Down)
                } else {
                    None
                });
                if let Some(step) = step {
                    crate::listnav::disarm_hover(&ctx);
                    *selected = crate::listnav::step_selection(
                        *selected, items.len(), step, crate::listnav::page_rows(&ctx),
                    );
                }
                if esc {
                    app.overlay = Overlay::None;
                } else if enter || tab {
                    if let Some(item) = items.get(*selected).cloned() {
                        let from = *replace_from;
                        let p = app.panes.get_mut(&id).unwrap();
                        p.input.truncate(from);
                        p.input.push_str(&item);
                        app.cursor_to_end = true;
                    }
                    app.overlay = Overlay::None;
                }
            }
            _ => {
                if up && !input_now.contains('\n') {
                    app.overlay = Overlay::History {
                        query: String::new(),
                        selected: 0,
                    };
                }
                if esc {
                    if let Some(p) = app.panes.get_mut(&id) {
                        p.selected_block = None;
                    }
                }
                if tab {
                    complete(app, id);
                }
                if enter {
                    if !input_now.trim().is_empty() {
                        run = Some(input_now.clone());
                    }
                }
            }
        }
        if accept_sugg {
            if let Some(s) = &suggestion {
                app.panes.get_mut(&id).unwrap().input.push_str(s);
                app.cursor_to_end = true;
            }
        }
        if ctrl_c {
            app.panes.get_mut(&id).unwrap().input.clear();
            app.overlay = Overlay::None;
        }
        if ctrl_l {
            app.do_action(Action::ClearBlocks, &ctx);
        }
        if let Some(cmd) = run {
            let p = app.panes.get_mut(&id).unwrap();
            p.input.clear();
            p.run(&cmd);
            app.record_history(id, &cmd);
            app.overlay = Overlay::None;
        }
    }

    // Centrado visual: egui centra el RECT del galley, no la tinta. Las
    // ascendas de la fuente pesan más que las descendas, así que la tinta queda
    // unos píxeles por encima del punto medio. Medimos el centro real del
    // galley (todas las filas, también con Shift+Enter) y bajamos el editor lo
    // justo para que la tinta quede exactamente a mitad entre la regla y la
    // statusline. El prefijo se pinta con el mismo galley para compartir base.
    let mut job = LayoutJob::default();
    job.append(
        &app.panes[&id].input,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: th.foreground,
            ..Default::default()
        },
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let galley_h = galley.size().y.max(1.0);
    let ink = galley.rows.iter().fold(None, |acc: Option<Rect>, row| {
        let b = row.visuals.mesh_bounds;
        if b.min.x.is_finite() && b.max.x > b.min.x && b.max.y > b.min.y {
            Some(acc.map_or(b, |r| r.union(b)))
        } else {
            acc
        }
    });
    let ink_mid = ink.map_or(galley_h * 0.5, |r| (r.min.y + r.max.y) * 0.5);
    let shift = (galley_h * 0.5 - ink_mid).clamp(0.0, 6.0);
    let rect = rect.translate(vec2(0.0, shift));

    // The editor, desplazado tras el prefijo de la cmdline. El prefijo y el
    // texto comparten la misma línea base; así el caret propio queda centrado
    // con la línea de escritura, lejos de la regla y de la statusline.
    let prompt_galley = ui
        .painter()
        .layout_no_wrap(prompt.to_string(), font.clone(), th.accent);
    ui.painter().galley(
        pos2(prompt_x, rect.center().y - galley_h * 0.5),
        prompt_galley,
        th.accent,
    );
    // El TextEdit se ubica arriba de su rect: le damos exactamente el alto del
    // galley, centrado en la franja, para que el texto quede al medio.
    let top = (rect.center().y - galley_h * 0.5).max(rect.top());
    let edit_rect = Rect::from_min_max(
        pos2(prompt_x + prompt_w, top),
        pos2(
            rect.right() - PAD_X,
            (top + galley_h).min(rect.bottom()).max(top + 1.0),
        ),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(edit_rect)
            .id_salt(("input_ui", id)),
    );
    // El caret de egui mide la fila completa (+3 px) y puede pasar del doble
    // del alto de la fuente. Lo desactivamos aquí y pintamos uno del alto de
    // la línea de texto, centrado y siempre dentro del editor.
    child.visuals_mut().text_cursor.stroke = Stroke::NONE;
    let pane = app.panes.get_mut(&id).unwrap();
    let before = pane.input.clone();
    let cwd = pane.cwd.clone();
    let mut layouter = input_layouter(th.clone(), font.clone(), cwd);
    let output = egui::TextEdit::multiline(&mut pane.input)
        .id(edit_id)
        .font(font.clone())
        .frame(egui::Frame::NONE)
        .align(egui::Align2::LEFT_CENTER)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .lock_focus(true)
        .text_color(th.foreground)
        .layouter(&mut layouter)
        .show(&mut child);
    if pane.input != before {
        pane.selected_block = None;
        if let Overlay::History { selected, .. } = &mut app.overlay {
            *selected = 0;
        }
        if matches!(app.overlay, Overlay::Completions { .. }) {
            app.overlay = Overlay::None;
        }
    }
    if kb && (app.focus_input || !output.response.has_focus()) && app.overlay_allows_input_focus() {
        output.response.request_focus();
        app.focus_input = false;
    }
    if app.cursor_to_end && focused {
        let len = app.panes[&id].input.chars().count();
        let mut state = output.state.clone();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(len))));
        state.store(ui.ctx(), edit_id);
        app.cursor_to_end = false;
        ui.ctx().request_repaint();
    }
    // Caret propio: 2 px de ancho y 1.1× el alto de la fuente (en vez de la
    // fila completa + 3 px que dibuja egui), centrado en la línea de texto y
    // confinado al editor con 4 px de aire arriba y abajo. El placeholder se
    // pinta después, con separación del caret.
    if output.response.has_focus() && ui.input(|i| i.focused) {
        if let Some(range) = output.state.cursor.range(&output.galley) {
            let cp = output.galley.pos_from_cursor(range.primary);
            let row_h = output
                .galley
                .rows
                .first()
                .map(|r| r.row.size.y)
                .unwrap_or(font.size * 1.1);
            let row_bottom = if cp.max.y > cp.min.y {
                cp.max.y
            } else {
                cp.min.y + row_h
            };
            let half = (font.size * 0.55).min(((rect.height() - 8.0) * 0.5).max(1.0));
            let cy = (output.galley_pos.y + (cp.min.y + row_bottom) * 0.5)
                .clamp(rect.top() + 4.0 + half, rect.bottom() - 4.0 - half);
            let cx = (output.galley_pos.x - output.galley.rect.left() + cp.min.x)
                .clamp(edit_rect.left() + 1.0, edit_rect.right() - 1.0);
            ui.painter().line_segment(
                [pos2(cx, cy - half), pos2(cx, cy + half)],
                Stroke::new(2.0, th.accent),
            );
            if before.is_empty() {
                ui.painter().text(
                    pos2(cx + 6.0, output.galley_pos.y + cp.min.y),
                    egui::Align2::LEFT_TOP,
                    "Escribe un comando…",
                    font.clone(),
                    th.faint(),
                );
            }
        }
    }
    // Ghost autosuggestion after the text.
    if focused && cursor_at_end {
        if let Some(s) = suggestion
            .as_ref()
            .filter(|_| !app.panes[&id].input.is_empty())
        {
            if let Some(last) = output.galley.rows.last() {
                let p = output.galley_pos + vec2(last.pos.x + last.row.size.x, last.pos.y);
                let first_line = s.lines().next().unwrap_or("");
                ui.painter().text(
                    p,
                    egui::Align2::LEFT_TOP,
                    first_line,
                    font.clone(),
                    th.faint(),
                );
            }
        }
    }
}

/// Tab completion: files and folders for the word under the cursor, and
/// commands from PATH for the first word.
fn complete(app: &mut App, id: PaneId) {
    let Some(p) = app.panes.get_mut(&id) else {
        return;
    };
    let input = p.input.clone();
    let word_start = input
        .rfind(|c: char| c == ' ' || c == '\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let word = &input[word_start..];
    let first_word = !input[..word_start].chars().any(|c| !c.is_whitespace());
    let mut items: Vec<String> = Vec::new();
    if first_word && !word.contains('/') && !word.is_empty() {
        if let Ok(path) = std::env::var("PATH") {
            for dir in path.split(':') {
                if let Ok(rd) = std::fs::read_dir(dir) {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if n.starts_with(word) && !items.contains(&n) {
                            items.push(n);
                        }
                    }
                }
            }
        }
    }
    // Paths.
    let expanded = if let Some(rest) = word.strip_prefix('~') {
        format!(
            "{}{}",
            dirs::home_dir()
                .map(|h| h.to_string_lossy().to_string())
                .unwrap_or_default(),
            rest
        )
    } else {
        word.to_string()
    };
    let (dir_part, name_part) = match expanded.rfind('/') {
        Some(i) => (&expanded[..=i], &expanded[i + 1..]),
        None => ("", expanded.as_str()),
    };
    let word_dir_prefix = match word.rfind('/') {
        Some(i) => &word[..=i],
        None => "",
    };
    let base = if dir_part.starts_with('/') {
        std::path::PathBuf::from(dir_part)
    } else {
        p.cwd.join(dir_part)
    };
    if let Ok(rd) = std::fs::read_dir(&base) {
        let mut v: Vec<String> = Vec::new();
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(name_part) && (name_part.starts_with('.') || !n.starts_with('.')) {
                let is_dir = e.path().is_dir();
                let esc = n.replace(' ', "\\ ");
                v.push(format!(
                    "{word_dir_prefix}{esc}{}",
                    if is_dir { "/" } else { "" }
                ));
            }
        }
        v.sort();
        items.extend(v);
    }
    items.sort();
    items.dedup();
    if items.is_empty() {
        return;
    }
    if items.len() == 1 {
        p.input.truncate(word_start);
        p.input.push_str(&items[0]);
        if !items[0].ends_with('/') {
            p.input.push(' ');
        }
        app.cursor_to_end = true;
        return;
    }
    // Longest common prefix first, then show the menu.
    let mut prefix = items[0].clone();
    for it in &items[1..] {
        while !it.starts_with(&prefix) {
            prefix.pop();
        }
    }
    if prefix.len() > word.len() {
        p.input.truncate(word_start);
        p.input.push_str(&prefix);
        app.cursor_to_end = true;
    }
    items.truncate(200);
    app.overlay = Overlay::Completions {
        items,
        selected: 0,
        replace_from: word_start,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monospace_width(s: &str) -> f32 {
        s.chars().count() as f32 * 8.0
    }

    #[test]
    fn bloque_markdown_envuelve_comando_y_salida() {
        assert_eq!(
            block_markdown("echo hola", "hola\n"),
            "```sh\n$ echo hola\nhola\n```"
        );
    }

    #[test]
    fn bloque_markdown_usa_cuatro_backticks_si_la_salida_los_tiene() {
        let salida = "```py\nprint(1)\n```\n";
        assert_eq!(
            block_markdown("cat f", salida),
            "````sh\n$ cat f\n```py\nprint(1)\n```\n````"
        );
    }

    #[test]
    fn texto_de_programas_cumple_contraste_minimo() {
        let th = crate::theme::by_name("TokyoNight");
        let font = FontId::monospace(13.0);
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let lum = |c: Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        let ratio = |c: Color32| {
            let (a, b) = (lum(c), lum(th.background));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        use crate::term::TColor;
        for fg in [TColor::Idx(0), TColor::Idx(8), TColor::Rgb(40, 40, 56)] {
            let style = Style {
                fg: Some(fg),
                ..Default::default()
            };
            let fmt = text_format(&th, &font, &style, false, 4.5, 16.0);
            assert!(
                ratio(fmt.color) >= 4.5,
                "contraste insuficiente para {fg:?}: {:?}",
                fmt.color
            );
        }
        // Desactivado (1.0) deja el ANSI negro exactamente como viene del programa.
        let negro = Style {
            fg: Some(TColor::Idx(0)),
            ..Default::default()
        };
        assert_eq!(
            text_format(&th, &font, &negro, false, 1.0, 16.0).color,
            th.ansi[0]
        );
        // Dim se atenúa pero mantiene un piso de 3:1.
        let atenuado = Style {
            fg: Some(TColor::Idx(0)),
            dim: true,
            ..Default::default()
        };
        assert!(ratio(text_format(&th, &font, &atenuado, false, 4.5, 16.0).color) >= 3.0);
    }

    #[test]
    fn comando_largo_se_envuelve_completo_con_prompt_largo_y_ancho_angosto() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut result = None;
        let out = ctx.run_ui(raw, |ui| {
            let p = ui.painter().clone();
            let font = FontId::monospace(13.0);
            // Prompt largo + metadata a la derecha + panel angosto: queda muy
            // poco sitio en la primera línea y mucho texto por envvolver.
            let prompt = " ~/proyectos (git:feature/pane-ui)  ";
            let prompt_w = p
                .layout_no_wrap(prompt.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x;
            let content_w = 300.0;
            let first_w = (content_w - prompt_w - 110.0).max(48.0);
            let rest_w = (content_w - prompt_w).max(48.0);
            let command = "cd '/Users/ana/proyectos/Frontend' && npm run build -- --watch";
            let width = |s: &str| {
                p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            };
            let lines = split_command_lines(command, &width, first_w, rest_w);
            assert!(lines.len() > 2, "debe envolver en varias líneas: {lines:?}");

            // Ninguna parte del comando se recorta: al quitar los espacios que
            // se insertan al partir, el texto resultante es el original.
            let sin_espacios = |s: &str| s.chars().filter(|c| *c != ' ').collect::<String>();
            assert_eq!(sin_espacios(&lines.concat()), sin_espacios(command));
            for frag in [
                "Frontend",
                "npm",
                "build",
                "--watch",
                "/Users/ana/proyectos",
            ] {
                assert!(
                    sin_espacios(&lines.concat()).contains(&sin_espacios(frag)),
                    "falta {frag:?} en {lines:?}"
                );
            }
            for (i, line) in lines.iter().enumerate() {
                let limit = if i == 0 { first_w } else { rest_w };
                assert!(
                    width(line) <= limit + 1.0,
                    "línea {i} demasiado ancha: {line:?}"
                );
            }

            // El galley usa exactamente esas líneas: el alto reservado coincide
            // con lo que se dibuja y nada se corta en el borde del panel.
            let job = command_job(&p, command, &font, Color32::WHITE, first_w, rest_w);
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            result = Some((lines, galley, rest_w));
        });
        out.drop_without_applying_deltas();
        let (lines, galley, rest_w) = result.unwrap();
        assert_eq!(galley.rows.len(), lines.len());
        assert!(galley.size().x <= rest_w + 1.0);
        assert!((galley.size().y / 15.0 - lines.len() as f32).abs() < 0.1);
    }

    #[test]
    fn pty_rows_fit_visible_area() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 300.0));
        // 20 px de padding a cada lado -> 38 columnas; 300/15 -> 20 filas.
        assert_eq!(pty_size(area, vec2(20.0, 15.0), 0.0, PAD_X), (20, 38));
        // El encabezado del bloque reserva 3 filas completas.
        assert_eq!(pty_size(area, vec2(20.0, 15.0), 45.0, PAD_X), (17, 38));
    }

    #[test]
    fn pty_size_has_floor() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(50.0, 10.0));
        assert_eq!(pty_size(area, vec2(20.0, 15.0), 0.0, PAD_X), (2, 10));
    }

    #[test]
    fn pty_cols_coinciden_con_el_interior_de_la_tarjeta() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 300.0));
        let cell = vec2(9.5, 15.0);
        // La tarjeta deja 8 px de margen y 14 de padding a cada lado: el pty
        // tiene que usar exactamente ese ancho para que la salida no se
        // envuelva antes ni después que el borde de la tarjeta.
        let (rows, cols) = pty_size(area, cell, 0.0, CARD_TEXT_X);
        let wrap = output_wrap(cols, cell.x);
        let inner = card_inner_width(area.width());
        assert!(wrap <= inner + 0.001, "wrap {wrap} > interior {inner}");
        assert!(inner - wrap < cell.x, "sobra más de una celda");
        assert_eq!(rows, 20);
    }

    #[test]
    fn output_wrap_es_el_ancho_real_del_pty() {
        let cell = 9.5;
        let cols = ((835.0 - PAD_X * 2.0) / cell).floor().max(10.0) as u16;
        assert_eq!(cols, 83);
        assert_eq!(output_wrap(cols, cell), cols as f32 * cell);
        // Nunca sobrepasa el panel menos PAD_X a cada lado.
        assert!(output_wrap(cols, cell) <= 835.0 - PAD_X * 2.0);
        // Con la tarjeta, las columnas salen de su ancho interior.
        let cols_card = ((835.0 - CARD_TEXT_X * 2.0) / cell).floor().max(10.0) as u16;
        assert_eq!(CARD_TEXT_X, CARD_MARGIN_X + CARD_PAD_X);
        assert_eq!(output_wrap(cols_card, cell), cols_card as f32 * cell);
        assert!(output_wrap(cols_card, cell) <= 835.0 - CARD_TEXT_X * 2.0);
    }

    #[test]
    fn estado_del_bloque_en_la_cabecera_de_la_tarjeta() {
        assert_eq!(statusline_h(vec2(10.0, 16.0)), 24.0);
        assert_eq!(statusline_h(vec2(2.0, 2.0)), 20.0);
        let th = crate::theme::by_name("Dark");
        let mut b = Block::new("ls".into(), "/tmp".into(), String::new());
        // En curso: sólo el punto que late (sin glifo ● duplicado).
        let live_buf = OutputBuffer::new();
        let s = block_status(&b, Some(&live_buf), false, &th);
        assert!(s.pulse && s.icon.is_none() && s.text.starts_with("en curso · "));
        // Sin terminar: sólo la hora de arranque.
        let s = block_status(&b, None, false, &th);
        assert!(!s.pulse && s.icon.is_none() && s.text.contains(':'));
        b.finished = Some(b.started + chrono::Duration::milliseconds(1500));
        b.exit_code = Some(0);
        let s = block_status(&b, None, false, &th);
        assert_eq!(s.text, "1.5s");
        assert_eq!(s.icon, Some('✓'));
        assert_eq!(s.icon_color, th.success());
        assert_eq!(s.text_color, th.faint());
        // Con los timestamps la hora va delante.
        let s = block_status(&b, None, true, &th);
        assert_eq!(s.text, format!("{} · 1.5s", b.started.format("%H:%M:%S")));
        // Fallido: ✗ salida N · duración, en rojo.
        b.exit_code = Some(3);
        let s = block_status(&b, None, false, &th);
        assert_eq!(s.text, "salida 3 · 1.5s");
        assert_eq!(s.icon, Some('✗'));
        assert_eq!(s.icon_color, th.error());
        assert!(th.warning() == th.ansi[3]);
    }

    #[test]
    fn solo_colapsa_bloques_ok_y_vacios() {
        let mut b = Block::new("true".into(), "/tmp".into(), String::new());
        // Sin terminar: no se colapsa.
        assert!(!is_collapsed(&b, None));
        b.finished = Some(b.started);
        b.exit_code = Some(0);
        assert!(b.output.is_empty());
        assert!(is_collapsed(&b, None));
        // Con salida no.
        let mut c = Block::new("true".into(), "/tmp".into(), String::new());
        c.finished = Some(c.started);
        c.exit_code = Some(0);
        c.output.lines.push(vec![Cell { ch: 'x', style: Style::default() }]);
        assert!(!is_collapsed(&c, None));
        // Fallido no.
        let mut f = Block::new("true".into(), "/tmp".into(), String::new());
        f.finished = Some(f.started);
        f.exit_code = Some(1);
        assert!(!is_collapsed(&f, None));
    }

    #[test]
    fn kv_columnas_segun_ancho() {
        // floor((ancho + 8) / (160 + 8)), mínimo 1.
        assert_eq!(kv_columns(100.0, 9), 1);
        assert_eq!(kv_columns(160.0, 9), 1);
        assert_eq!(kv_columns(327.0, 9), 1);
        assert_eq!(kv_columns(328.0, 9), 2);
        assert_eq!(kv_columns(496.0, 9), 3);
        assert_eq!(kv_columns(740.0, 9), 4);
        assert_eq!(kv_columns(790.0, 9), 4);
        // Acotadas a la cantidad de ítems.
        assert_eq!(kv_columns(790.0, 3), 3);
        assert_eq!(kv_columns(790.0, 0), 1);
    }

    #[test]
    fn valor_vacio_y_nota_de_las_tarjetas_clave_valor() {
        for v in ["", " ", "-", "—", "\"\"", "null"] {
            assert!(kv_value_is_empty(v), "{v:?}");
        }
        assert!(!kv_value_is_empty("0"));
        assert_eq!(kv_split_note("2 (por defecto)"), ("2", Some("por defecto")));
        assert_eq!(kv_split_note("main"), ("main", None));
        assert_eq!(kv_split_note("(solo nota)"), ("(solo nota)", None));
    }

    #[test]
    fn items_colorean_rutas_flechas_y_deltas() {
        let th = crate::theme::by_name("Dark");
        let runs = item_runs("src/main.rs → listo (3 archivos) +12 -3", &th);
        let color_de = |texto: &str| {
            runs.iter()
                .find(|(t, _)| t.contains(texto))
                .map(|(_, c)| *c)
                .unwrap()
        };
        assert_eq!(color_de("src/main.rs"), th.foreground);
        assert_eq!(color_de("→"), th.faint());
        assert_eq!(color_de("(3 archivos)"), th.faint());
        assert_eq!(color_de("+12"), th.success());
        assert_eq!(color_de("-3"), th.error());
        let texto: String = runs.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(texto, "src/main.rs → listo (3 archivos) +12 -3");
        assert!(token_is_path("Cargo.toml"));
        assert!(token_is_path("./x"));
        assert!(!token_is_path("2.0s"));
        assert!(!token_is_path("listo"));
    }

    #[test]
    fn pie_de_sugerencia_colorea_versiones() {
        let th = crate::theme::by_name("Dark");
        let runs = hint_runs("pnpm 11.20.0 → 12.26.0 disponible", &th);
        let color_de = |texto: &str| runs.iter().find(|(t, _)| t == texto).map(|(_, c)| *c).unwrap();
        assert_eq!(color_de("pnpm"), th.muted());
        assert_eq!(color_de("11.20.0"), th.ansi[5]);
        assert_eq!(color_de("→"), th.faint());
        assert_eq!(color_de("12.26.0"), th.success());
        assert_eq!(color_de("disponible"), th.muted());
    }

    #[test]
    fn detalle_del_banner_cumple_contraste_en_todos_los_temas() {
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        let lum = |c: Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        for th in crate::theme::themes() {
            let (a, b) = (lum(warn_detail_color(&th)), lum(warn_bg(&th)));
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(ratio >= 4.5, "{}: contraste {ratio}", th.name);
        }
    }

    #[test]
    fn grilla_kv_reparte_todo_el_ancho() {
        for (w, n) in [(308.0_f32, 4_usize), (470.0, 3), (790.0, 3), (790.0, 9), (200.0, 2)] {
            let cols = kv_columns(w, n);
            let cw = kv_cell_width(w, cols);
            let total = cw * cols as f32 + KV_GAP * (cols - 1) as f32;
            assert!((total - w).abs() < 0.01, "w={w} n={n}: {total}");
            assert!(cw >= KV_MIN_W || cols == 1);
        }
    }

    #[test]
    fn output_job_con_rango_solo_toma_esas_lineas() {
        let th = crate::theme::by_name("");
        let font = FontId::monospace(13.0);
        let line = |s: &str| -> Vec<Cell> {
            s.chars()
                .map(|ch| Cell {
                    ch,
                    style: Style::default(),
                })
                .collect()
        };
        let lines = vec![line("uno"), line("dos"), line("tres"), line("cuatro")];
        let (job, _) = output_job(&lines[1..3], &th, &font, 400.0, false, 1.0, 1.0);
        assert_eq!(job.text, "dos\ntres");
        let (job, _) = output_job(&lines[..], &th, &font, 400.0, false, 1.0, 1.0);
        assert_eq!(job.text, "uno\ndos\ntres\ncuatro");
        let (job, boxes) = output_job(&lines[3..], &th, &font, 400.0, false, 1.0, 1.0);
        assert_eq!(job.text, "cuatro");
        assert!(boxes.is_empty());
    }

    #[test]
    fn card_gap_entre_colapsadas_y_entre_tarjetas() {
        assert_eq!(card_gap(false, false), CARD_GAP);
        assert_eq!(card_gap(true, true), CARD_GAP_MIN);
        // Compacta junto a una tarjeta normal: aire normal.
        assert_eq!(card_gap(true, false), CARD_GAP);
        assert_eq!(card_gap(false, true), CARD_GAP);
    }

    #[test]
    fn punto_que_late_oscila_entre_04_y_1() {
        // Picos y valles dentro del rango pedido.
        assert!(pulse_alpha(0.4) > 0.999);
        assert!(pulse_alpha(1.178) < 0.001 + 0.4);
        let mut t = 0.0;
        while t < 12.0 {
            let a = pulse_alpha(t);
            assert!((0.4..=1.0).contains(&a), "t={t} alpha={a}");
            t += 0.013;
        }
    }

    #[test]
    fn statusline_click_decision_idle_and_running() {
        for kind in [PickerKind::Dir, PickerKind::Branch, PickerKind::Node] {
            assert_eq!(statusline_click(kind, false, true), StatusClick::Picker);
            assert!(statusline_can_click(kind, false, false, false));
        }
        assert_eq!(
            statusline_click(PickerKind::Dir, true, true),
            StatusClick::NewTab
        );
        assert_eq!(
            statusline_click(PickerKind::Dir, true, false),
            StatusClick::CopyPath
        );
        assert_eq!(
            statusline_click(PickerKind::Branch, true, true),
            StatusClick::CheckoutBackground
        );
        // Con un programa en curso, Node también abre el selector y aplica el
        // cambio en una pestaña nueva (en vez de quedar deshabilitado).
        assert_eq!(
            statusline_click(PickerKind::Node, true, true),
            StatusClick::NewTab
        );

        // Sólo overlay y ⌘F bloquean; ningún segmento queda deshabilitado.
        assert!(!statusline_can_click(PickerKind::Node, true, true, false));
        assert!(!statusline_can_click(PickerKind::Dir, false, true, false));
        assert!(!statusline_can_click(
            PickerKind::Branch,
            false,
            false,
            true
        ));
        assert!(statusline_can_click(PickerKind::Dir, true, false, false));
        assert!(statusline_can_click(PickerKind::Branch, true, false, false));
        assert!(statusline_can_click(PickerKind::Node, true, false, false));
    }

    /// Frame real de egui: el orden de `show_pane` (input → statusline → ×) no
    /// le roba el clic al segmento porque el × no solapa su rect.
    #[test]
    fn statusline_hit_test_con_orden_de_show_pane() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let status = Rect::from_min_max(pos2(0.0, 570.0), pos2(800.0, 594.0));
        let center = status.center();

        fn frame(
            ctx: &egui::Context,
            screen: Rect,
            pos: egui::Pos2,
            phase: u8,
            overlaps: bool,
        ) -> [bool; 3] {
            let events = match phase {
                0 => vec![Event::PointerMoved(pos)],
                1 => vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                }],
                _ => vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
            };
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                time: Some(phase as f64 * 0.1),
                ..Default::default()
            };
            let mut clicks = [false; 3];
            let out = ctx.run_ui(raw, |ui| {
                let r_input = ui.interact(
                    Rect::from_min_max(pos2(0.0, 540.0), pos2(800.0, 568.0)),
                    Id::new("input"),
                    Sense::click(),
                );
                let status_rect = Rect::from_min_max(pos2(0.0, 570.0), pos2(800.0, 594.0));
                let r_status = ui.interact(
                    status_rect,
                    Id::new(("statusline", 7_u64, PickerKind::Dir)),
                    Sense::click(),
                );
                let close_rect = if overlaps {
                    status_rect
                } else {
                    widgets::close_rect(screen)
                };
                let r_close = ui.interact(close_rect, Id::new("pane_close"), Sense::click());
                clicks = [r_input.clicked(), r_status.clicked(), r_close.clicked()];
            });
            out.drop_without_applying_deltas();
            clicks
        }

        let ctx = egui::Context::default();
        frame(&ctx, screen, center, 0, false);
        frame(&ctx, screen, center, 1, false);
        assert_eq!(frame(&ctx, screen, center, 2, false), [false, true, false]);

        // Demostración del mecanismo (hipótesis a): si un widget posterior
        // solapara la statusline, el último interact se quedaría con el clic.
        let ctx2 = egui::Context::default();
        frame(&ctx2, screen, center, 0, true);
        frame(&ctx2, screen, center, 1, true);
        assert_eq!(frame(&ctx2, screen, center, 2, true), [false, false, true]);
    }
}
