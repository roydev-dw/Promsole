//! Terminal stream handling: a styled line buffer for block output and a
//! stream parser that splits the shell's byte stream into blocks using the
//! shell-integration markers (OSC 133 A/C/D, OSC 7 cwd, OSC 6973 git branch,
//! OSC 6974 node version).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TColor {
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<TColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<TColor>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub inverse: bool,
    /// Índice en `OutputBuffer::links` (OSC 8). `None` = sin enlace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub ch: char,
    pub style: Style,
}

/// A run of equally-styled text; the stored form of a line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub t: String,
    #[serde(default, skip_serializing_if = "is_default_style")]
    pub s: Style,
}

fn is_default_style(s: &Style) -> bool {
    *s == Style::default()
}

/// Upper bound of lines kept per block.
pub const MAX_BLOCK_LINES: usize = 20_000;
/// Holgura antes de recortar: quitar la cabecera de un `Vec` de 20 000 líneas
/// por cada línea nueva costaba O(n) por línea (congelaba la UI con salidas
/// enormes). Se recorta de golpe cuando se pasa por esta holgura.
const TRIM_SLACK: usize = 1_000;
/// Líneas de un bloque que se maquetan y dibujan como máximo. El resto sigue
/// en el buffer (para copiar) pero no se maqueta.
pub const DISPLAY_MAX_LINES: usize = 2_000;

/// Cuántas líneas iniciales de `total` se omiten al dibujar. Función pura.
pub fn display_skip(total: usize) -> usize {
    total.saturating_sub(DISPLAY_MAX_LINES)
}

/// The output of one block: lines of styled cells with a cursor so that
/// carriage returns, erase-line and simple cursor moves (progress bars) work.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputBuffer {
    pub lines: Vec<Vec<Cell>>,
    row: usize,
    col: usize,
    style: Style,
    pub version: u64,
    dropped: usize,
    /// Filas visibles del pty; lo que queda por encima es scrollback.
    screen_rows: usize,
    /// URIs registradas por OSC 8; `Style::link` es un índice aquí.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
}

impl Default for OutputBuffer {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            row: 0,
            col: 0,
            style: Style::default(),
            version: 0,
            dropped: 0,
            screen_rows: 24,
            links: Vec::new(),
        }
    }
}

impl OutputBuffer {
    pub fn new() -> Self {
        Self { lines: vec![Vec::new()], ..Default::default() }
    }

    pub fn set_screen_rows(&mut self, rows: usize) {
        self.screen_rows = rows.clamp(1, MAX_BLOCK_LINES);
    }

    fn screen_top(&self) -> usize {
        self.lines.len().saturating_sub(self.screen_rows)
    }

    /// `CSI 2J`: deja la pantalla vacía sin borrar el scrollback. Igual que
    /// xterm con scroll-on-clear, desplaza la pantalla actual al historial y
    /// abre una pantalla nueva, así el contenido previo aparece una sola vez.
    fn clear_screen(&mut self) {
        let top = self.screen_top();
        let visible = &self.lines[top..];
        if visible.iter().any(|l| l.iter().any(|c| c.ch != ' ')) {
            // Agregar una pantalla completa mueve la anterior al scrollback;
            // el cursor queda en la primera fila de la pantalla nueva.
            self.row = self.lines.len() + self.screen_rows - 1;
            self.ensure_row();
        }
        self.row = self.screen_top();
        self.col = 0;
    }

    pub fn from_runs(lines: &[Vec<Run>]) -> Self {
        let mut b = Self::new();
        b.lines.clear();
        for l in lines {
            let mut row = Vec::new();
            for r in l {
                for ch in r.t.chars() {
                    row.push(Cell { ch, style: r.s });
                }
            }
            b.lines.push(row);
        }
        if b.lines.is_empty() {
            b.lines.push(Vec::new());
        }
        b.row = b.lines.len() - 1;
        b.col = b.lines[b.row].len();
        b.version = 1;
        b
    }

    pub fn to_runs(&self, max_lines: usize) -> Vec<Vec<Run>> {
        let lines = self.trimmed_lines();
        let start = lines.len().saturating_sub(max_lines);
        lines[start..]
            .iter()
            .map(|l| {
                let mut runs: Vec<Run> = Vec::new();
                for c in l.iter() {
                    match runs.last_mut() {
                        Some(r) if r.s == c.style => r.t.push(c.ch),
                        _ => runs.push(Run { t: c.ch.to_string(), s: c.style }),
                    }
                }
                runs
            })
            .collect()
    }

    /// Lines without trailing blank lines.
    pub fn trimmed_lines(&self) -> &[Vec<Cell>] {
        let mut end = self.lines.len();
        while end > 0 && self.lines[end - 1].iter().all(|c| c.ch == ' ') {
            end -= 1;
        }
        &self.lines[..end]
    }

    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for (i, l) in self.trimmed_lines().iter().enumerate() {
            if i > 0 {
                s.push('\n');
            }
            let line: String = l.iter().map(|c| c.ch).collect();
            s.push_str(line.trim_end());
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        self.trimmed_lines().is_empty()
    }

    pub fn dropped_lines(&self) -> usize {
        self.dropped
    }

    fn touch(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    /// Registra una URI de OSC 8 y devuelve su índice, o `None` si se ignora.
    /// Reutiliza el último índice si la URI es idéntica. Límite: 10_000 enlaces
    /// y 2048 bytes por URI. Sólo se aceptan esquemas http, https, file, mailto.
    pub fn intern_link(&mut self, uri: &str) -> Option<u32> {
        const MAX_LINKS: usize = 10_000;
        const MAX_URI_LEN: usize = 2048;
        if uri.len() > MAX_URI_LEN {
            return None;
        }
        let allowed = uri.starts_with("http://")
            || uri.starts_with("https://")
            || uri.starts_with("file://")
            || uri.starts_with("mailto:");
        if !allowed {
            return None;
        }
        if self.links.len() >= MAX_LINKS {
            return None;
        }
        let idx = if let Some(last) = self.links.last() {
            if last == uri {
                (self.links.len() - 1) as u32
            } else {
                self.links.push(uri.to_string());
                (self.links.len() - 1) as u32
            }
        } else {
            self.links.push(uri.to_string());
            0
        };
        Some(idx)
    }

    /// Abre un enlace OSC 8: registra la URI y la aplica al estilo actual.
    /// Una URI rechazada se ignora (el enlace anterior sigue activo).
    pub fn set_link(&mut self, uri: &str) {
        if let Some(idx) = self.intern_link(uri) {
            self.style.link = Some(idx);
        }
    }

    /// Cierra el enlace OSC 8 activo (URI vacía).
    pub fn clear_link(&mut self) {
        self.style.link = None;
    }

    /// Rangos de caracteres (índices en el texto concatenado de las líneas
    /// visibles, saltos de línea incluidos como 1 char) con sus URIs OSC 8.
    /// Es la parte pura de lo que `output_job` usa para pintar y hit-testear.
    pub fn osc8_ranges(&self) -> Vec<(std::ops::Range<usize>, String)> {
        let all = self.trimmed_lines();
        let lines = &all[display_skip(all.len())..];
        let mut ranges = Vec::new();
        let mut char_index = 0;
        for (li, line) in lines.iter().enumerate() {
            let mut start = 0;
            while start < line.len() {
                let st = line[start].style;
                let mut end = start;
                let mut len = 0;
                while end < line.len() && line[end].style == st {
                    end += 1;
                    len += 1;
                }
                // Igual que output_job: recorta el trailing de la última run.
                let mut text_len = len;
                if end == line.len() && st.bg.is_none() && !st.inverse {
                    let text: String = line[start..end].iter().map(|c| c.ch).collect();
                    text_len = text.trim_end().chars().count();
                }
                if let Some(link_idx) = st.link {
                    if let Some(uri) = self.links.get(link_idx as usize) {
                        let range = char_index..char_index + text_len;
                        if !range.is_empty() {
                            ranges.push((range, uri.clone()));
                        }
                    }
                }
                char_index += text_len;
                start = end;
            }
            if li + 1 < lines.len() {
                char_index += 1; // '\n'
            }
        }
        ranges
    }

    fn ensure_row(&mut self) {
        while self.lines.len() <= self.row {
            self.lines.push(Vec::new());
        }
        if self.lines.len() > MAX_BLOCK_LINES + TRIM_SLACK {
            let extra = self.lines.len() - MAX_BLOCK_LINES;
            self.lines.drain(0..extra);
            self.row = self.row.saturating_sub(extra);
            self.dropped += extra;
        }
    }

    pub fn print(&mut self, ch: char) {
        self.ensure_row();
        let style = self.style;
        let line = &mut self.lines[self.row];
        while line.len() < self.col {
            line.push(Cell { ch: ' ', style: Style::default() });
        }
        if self.col < line.len() {
            line[self.col] = Cell { ch, style };
        } else {
            line.push(Cell { ch, style });
        }
        self.col += 1;
        self.touch();
    }

    pub fn execute(&mut self, b: u8) {
        match b {
            b'\n' | 0x0b | 0x0c => {
                self.row += 1;
                self.col = 0; // the tty translates \n to \r\n (onlcr)
                self.ensure_row();
            }
            b'\r' => self.col = 0,
            0x08 => self.col = self.col.saturating_sub(1),
            b'\t' => {
                let next = (self.col / 8 + 1) * 8;
                while self.col < next {
                    self.print(' ');
                }
            }
            _ => {}
        }
        self.touch();
    }

    fn erase_line(&mut self, mode: u16) {
        self.ensure_row();
        let col = self.col;
        let line = &mut self.lines[self.row];
        match mode {
            0 => line.truncate(col),
            1 => {
                for c in line.iter_mut().take(col + 1) {
                    c.ch = ' ';
                }
            }
            _ => line.clear(),
        }
    }

    pub fn csi(&mut self, params: &[u16], intermediates: &[u8], action: char) {
        if !intermediates.is_empty() {
            return;
        }
        let p = |i: usize, d: u16| -> u16 {
            match params.get(i) {
                Some(&0) | None => d,
                Some(&v) => v,
            }
        };
        match action {
            'm' => self.sgr(params),
            'K' => self.erase_line(params.first().copied().unwrap_or(0)),
            'J' => {
                let mode = params.first().copied().unwrap_or(0);
                match mode {
                    0 => {
                        // Sólo desde el cursor hasta el final de la pantalla.
                        let top = self.screen_top();
                        self.erase_line(0);
                        self.lines.truncate((self.row + 1).max(top));
                    }
                    1 => {
                        // Desde el inicio de la pantalla hasta el cursor.
                        let top = self.screen_top();
                        let end = self.row.min(self.lines.len().saturating_sub(1));
                        for line in &mut self.lines[top..=end] {
                            for c in line {
                                c.ch = ' ';
                            }
                        }
                    }
                    2 => self.clear_screen(),
                    // CSI 3J borra el scrollback en una terminal real; aquí lo
                    // ignoramos a propósito para conservar la conversación.
                    _ => {}
                }
            }
            'G' | '`' => self.col = p(0, 1) as usize - 1,
            'C' | 'a' => self.col += p(0, 1) as usize,
            'D' => self.col = self.col.saturating_sub(p(0, 1) as usize),
            'A' => {
                let top = self.screen_top();
                self.row = self.row.saturating_sub(p(0, 1) as usize).max(top);
            }
            'B' | 'e' => {
                self.row += p(0, 1) as usize;
                self.ensure_row();
            }
            'E' => {
                self.row += p(0, 1) as usize;
                self.col = 0;
                self.ensure_row();
            }
            'F' => {
                let top = self.screen_top();
                self.row = self.row.saturating_sub(p(0, 1) as usize).max(top);
                self.col = 0;
            }
            'H' | 'f' => {
                // Fila absoluta relativa a la pantalla visible, no al buffer.
                let top = self.screen_top();
                let r = p(0, 1) as usize - 1;
                self.row = top + r.min(self.screen_rows - 1);
                self.col = p(1, 1) as usize - 1;
                self.ensure_row();
            }
            'X' => {
                let n = p(0, 1) as usize;
                self.ensure_row();
                let col = self.col;
                let line = &mut self.lines[self.row];
                for i in col..(col + n).min(line.len()) {
                    line[i].ch = ' ';
                }
            }
            'P' => {
                let n = p(0, 1) as usize;
                self.ensure_row();
                let col = self.col;
                let line = &mut self.lines[self.row];
                if col < line.len() {
                    let end = (col + n).min(line.len());
                    line.drain(col..end);
                }
            }
            _ => {}
        }
        self.touch();
    }

    fn sgr(&mut self, params: &[u16]) {
        if params.is_empty() {
            let link = self.style.link;
            self.style = Style::default();
            self.style.link = link;
            return;
        }
        let mut i = 0;
        while i < params.len() {
            let v = params[i];
            match v {
                0 => {
                    let link = self.style.link;
                    self.style = Style::default();
                    self.style.link = link;
                }
                1 => self.style.bold = true,
                2 => self.style.dim = true,
                3 => self.style.italic = true,
                4 => self.style.underline = true,
                7 => self.style.inverse = true,
                21 | 22 => {
                    self.style.bold = false;
                    self.style.dim = false
                }
                23 => self.style.italic = false,
                24 => self.style.underline = false,
                27 => self.style.inverse = false,
                30..=37 => self.style.fg = Some(TColor::Idx((v - 30) as u8)),
                39 => self.style.fg = None,
                40..=47 => self.style.bg = Some(TColor::Idx((v - 40) as u8)),
                49 => self.style.bg = None,
                90..=97 => self.style.fg = Some(TColor::Idx((v - 90 + 8) as u8)),
                100..=107 => self.style.bg = Some(TColor::Idx((v - 100 + 8) as u8)),
                38 | 48 => {
                    let mode = params.get(i + 1).copied().unwrap_or(0);
                    let color = if mode == 5 {
                        let c = params.get(i + 2).copied().unwrap_or(0) as u8;
                        i += 2;
                        Some(TColor::Idx(c))
                    } else if mode == 2 {
                        let r = params.get(i + 2).copied().unwrap_or(0) as u8;
                        let g = params.get(i + 3).copied().unwrap_or(0) as u8;
                        let b = params.get(i + 4).copied().unwrap_or(0) as u8;
                        i += 4;
                        Some(TColor::Rgb(r, g, b))
                    } else {
                        None
                    };
                    if v == 38 {
                        self.style.fg = color;
                    } else {
                        self.style.bg = color;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// What the stream parser reports to its pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// OSC 133;A – the shell is ready for a command.
    PromptStart,
    /// OSC 133;C – the command started; output follows.
    CommandStart,
    /// OSC 133;D;<exit> – the command finished.
    CommandEnd(i32),
    /// OSC 7 – working directory.
    Cwd(String),
    /// OSC 6973;git;<branch> – current git branch (empty when none).
    GitBranch(String),
    /// OSC 6974;<version> – active Node version (empty when Node is missing).
    NodeVersion(String),
    /// Alternate screen entered (true) or left (false).
    AltScreen(bool),
    /// OSC 0/2 – window title set by a program.
    Title(String),
    /// OSC 9;4 – progreso del comando en curso (`None` = quitar).
    Progress(Option<Progress>),
}

/// Progreso informado por OSC 9;4 (ConEmu / Windows Terminal).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// Estado 1: avance normal, 0..=100.
    Normal(u8),
    /// Estado 2: error, 0..=100.
    Error(u8),
    /// Estado 3 (o estado 1 sin porcentaje): sin porcentaje conocido.
    Indeterminate,
    /// Estado 4: en pausa, 0..=100 (100 si no se informa).
    Paused(u8),
}

impl Progress {
    /// Porcentaje conocido (0..=100), si lo hay.
    pub fn percent(self) -> Option<u8> {
        match self {
            Progress::Normal(p) | Progress::Error(p) | Progress::Paused(p) => Some(p),
            Progress::Indeterminate => None,
        }
    }
}

/// Interpreta los parámetros de `OSC 9 ; 4 ; estado ; porcentaje`.
/// `estado` y `porcentaje` son los textos tras `9;4;`. Devuelve `None` si
/// la secuencia no es válida; `Some(None)` si pide quitar el progreso.
pub fn parse_progress(state: &str, pct: &str) -> Option<Option<Progress>> {
    let state: u8 = state.trim().parse().ok()?;
    let pct = pct.trim().parse::<u32>().ok().map(|p| p.min(100) as u8);
    match state {
        0 => Some(None),
        1 => Some(Some(pct.map_or(Progress::Indeterminate, Progress::Normal))),
        2 => Some(Some(Progress::Error(pct.unwrap_or(100)))),
        3 => Some(Some(Progress::Indeterminate)),
        // Sin porcentaje, «en pausa» sigue siendo pausa (Claude te necesita).
        4 => Some(Some(Progress::Paused(pct.unwrap_or(100)))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::{Performer, Stream};

    fn run(bytes: &[u8], rows: u16) -> OutputBuffer {
        let mut st = Stream::default();
        st.set_rows(rows);
        st.current = Some(OutputBuffer::new());
        st.set_rows(rows);
        let mut parser = vte::Parser::new();
        parser.advance(&mut Performer { s: &mut st }, bytes);
        st.finished.pop_front().or_else(|| st.current.take()).unwrap()
    }

    fn line_text(line: &[Cell]) -> String {
        line.iter().map(|c| c.ch).collect()
    }

    #[test]
    fn estado_4_sin_porcentaje_es_pausa() {
        assert_eq!(parse_progress("4", ""), Some(Some(Progress::Paused(100))));
        assert_eq!(parse_progress("4", "30"), Some(Some(Progress::Paused(30))));
        assert_eq!(parse_progress("3", ""), Some(Some(Progress::Indeterminate)));
    }

    #[test]
    fn clear_keeps_scrollback() {
        let mut bytes = Vec::new();
        for i in 1..=100 {
            bytes.extend_from_slice(format!("linea{i}\n").as_bytes());
        }
        bytes.extend_from_slice(b"\x1b[2J\x1b[3J\x1b[Hnuevo");
        let b = run(&bytes, 20);
        let text = b.plain_text();
        for i in 1..=100 {
            assert!(text.lines().any(|l| l == format!("linea{i}")), "perdió linea{i}");
        }
        assert!(text.ends_with("nuevo"));
        assert_eq!(text.lines().filter(|l| *l == "linea1").count(), 1);
    }

    #[test]
    fn ink_region_rewrite_does_not_duplicate_lines() {
        let mut bytes = b"uno\ndos\ntres".to_vec();
        for _ in 0..2 {
            bytes.extend_from_slice(b"\x1b[3A");
            for l in ["uno", "dos", "tres"] {
                bytes.extend_from_slice(b"\x1b[2K\r");
                bytes.extend_from_slice(l.as_bytes());
                bytes.push(b'\n');
            }
        }
        // `2J` sobre una región ya dibujada: la región vieja va al scrollback
        // una sola vez y la nueva se dibuja desde el inicio de pantalla.
        bytes.extend_from_slice(b"\x1b[2J\x1b[3J\x1b[H");
        bytes.extend_from_slice(b"nuevo1\nnuevo2\nnuevo3");
        let b = run(&bytes, 20);
        let text = b.plain_text();
        assert_eq!(text.matches("uno").count(), 1, "texto:\n{text}");
        assert_eq!(text.matches("dos").count(), 1);
        assert_eq!(text.matches("tres").count(), 1);
        assert!(text.ends_with("nuevo1\nnuevo2\nnuevo3"));
    }

    #[test]
    fn absolute_cursor_uses_real_screen_rows() {
        let mut bytes = Vec::new();
        for i in 1..=100 {
            if i > 1 {
                bytes.push(b'\n');
            }
            bytes.extend_from_slice(format!("linea{i}").as_bytes());
        }
        bytes.extend_from_slice(b"\x1b[5;1HX");
        let b = run(&bytes, 20);
        assert_eq!(b.lines[100 - 20 + 4][0].ch, 'X', "línea: {:?}", line_text(&b.lines[100 - 20 + 4]));
    }

    #[test]
    fn cap_and_dropped_still_work() {
        let mut bytes = Vec::new();
        let total = MAX_BLOCK_LINES + TRIM_SLACK + 5;
        for i in 1..=total {
            if i > 1 {
                bytes.push(b'\n');
            }
            bytes.extend_from_slice(format!("x{i}").as_bytes());
        }
        let b = run(&bytes, 20);
        assert_eq!(b.lines.len(), MAX_BLOCK_LINES + 4, "recorta de golpe hasta el límite");
        assert_eq!(b.dropped_lines() + b.lines.len(), total);
        assert!(b.lines.len() <= MAX_BLOCK_LINES + TRIM_SLACK);
    }

    #[test]
    fn display_skip_limita_lo_que_se_maqueta() {
        assert_eq!(display_skip(0), 0);
        assert_eq!(display_skip(DISPLAY_MAX_LINES), 0);
        assert_eq!(display_skip(DISPLAY_MAX_LINES + 7), 7);
        assert_eq!(display_skip(20_000), 20_000 - DISPLAY_MAX_LINES);
    }

    #[test]
    fn osc8_ida_y_vuelta_con_serde() {
        // Buffer con un enlace OSC 8: ida y vuelta por JSON debe conservar
        // el texto, la URI y el índice del estilo.
        let mut b = OutputBuffer::new();
        b.set_link("https://example.com");
        for ch in "enlace".chars() {
            b.print(ch);
        }
        b.clear_link();
        b.print(' ');
        b.print('!');
        let json = serde_json::to_string(&b).unwrap();
        let back: OutputBuffer = serde_json::from_str(&json).unwrap();
        assert_eq!(back.links, vec!["https://example.com".to_string()]);
        for c in &back.lines[0][..6] {
            assert_eq!(c.style.link, Some(0));
        }
        assert_eq!(back.plain_text(), "enlace !");
    }

    #[test]
    fn osc8_serde_sin_enlaces_omite_el_campo() {
        let b = OutputBuffer::new();
        let json = serde_json::to_string(&b).unwrap();
        assert!(!json.contains("links"), "json: {json}");
        assert!(!json.contains("\"link\""), "un estilo por defecto no debe serializar link: {json}");
    }

    #[test]
    fn osc8_ranges_de_un_buffer_con_enlace() {
        // Línea 1: "ab" enlazado + "x" normal. Línea 2: "y" enlazado.
        let mut b = OutputBuffer::new();
        b.set_link("https://a.com");
        b.print('a');
        b.print('b');
        b.clear_link();
        b.print('x');
        b.execute(b'\n');
        b.set_link("https://b.com");
        b.print('y');
        let ranges = b.osc8_ranges();
        assert_eq!(
            ranges,
            vec![(0..2, "https://a.com".to_string()), (4..5, "https://b.com".to_string())],
            // cuenta: "abx" (3 chars) + '\n' (1) + "y"
        );
    }

    #[test]
    fn osc8_ranges_vacio_sin_enlaces() {
        let mut b = OutputBuffer::new();
        for ch in "solo texto".chars() {
            b.print(ch);
        }
        assert!(b.osc8_ranges().is_empty());
    }

    #[test]
    fn osc8_ranges_cuenta_el_recorte_del_galley() {
        // La última run de una línea se recorta en el galley: los índices
        // deben usar el texto recortado, no el crudo.
        let mut b = OutputBuffer::new();
        b.set_link("https://a.com");
        for ch in "ab  ".chars() {
            b.print(ch);
        }
        b.clear_link();
        b.execute(b'\n');
        b.set_link("https://b.com");
        b.print('y');
        // Galley: "ab\n y" → "ab" (2) + '\n' (1) + "y" (1).
        let ranges = b.osc8_ranges();
        assert_eq!(
            ranges,
            vec![(0..2, "https://a.com".to_string()), (3..4, "https://b.com".to_string())],
        );
    }

    #[test]
    fn sgr_cero_no_borra_el_enlace_pero_si_el_resto() {
        let mut b = OutputBuffer::new();
        b.set_link("https://a.com");
        b.style.bold = true;
        b.style.fg = Some(TColor::Idx(1));
        // CSI 0m: resetea todo menos el enlace (los links no dependen del SGR).
        b.csi(&[0], &[], 'm');
        assert_eq!(b.style.link, Some(0));
        assert!(!b.style.bold);
        assert_eq!(b.style.fg, None);
        // CSI m sin parámetros hace lo mismo.
        b.style.bold = true;
        b.csi(&[], &[], 'm');
        assert_eq!(b.style.link, Some(0));
        assert!(!b.style.bold);
    }
}

