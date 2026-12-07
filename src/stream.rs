//! Splits a shell's byte stream into blocks using shell-integration markers.

use egui::Color32;

use crate::mouse::MouseMode;
use crate::term::{Marker, OutputBuffer};
use crate::theme::{self, Palette};

/// Respuesta xterm a una consulta de color: cada byte se repite para formar
/// cuatro dígitos hexadecimales por canal (1a → 1a1a).
pub fn osc_color_reply(code: u8, color: Color32, bell_terminated: bool) -> Vec<u8> {
    let hx = |v: u8| format!("{v:02x}{v:02x}");
    let end = if bell_terminated { "\x07" } else { "\x1b\\" };
    format!(
        "\x1b]{code};rgb:{}/{}/{}{end}",
        hx(color.r()),
        hx(color.g()),
        hx(color.b())
    )
    .into_bytes()
}

/// Tamaño máximo admitido para el texto de un OSC 52 (1 MiB): un programa no
/// debería usar el portapapeles como canal de transferencia.
const MAX_OSC52_BYTES: usize = 1024 * 1024;

/// Decodificador base64 mínimo, sin dependencias nuevas. Acepta el alfabeto
/// estándar, padding opcional y `=` sólo al final; descarta payloads que
/// pasarían el límite antes de reservar memoria.
fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut pad = 0;
    while input.get(input.len().wrapping_sub(1 + pad)).copied() == Some(b'=') {
        pad += 1;
    }
    if pad > 2 || (pad > 0 && input.len() % 4 != 0) {
        return None;
    }
    let data_len = input.len() - pad;
    let groups = data_len / 4;
    let rem = data_len % 4;
    if rem == 1 {
        return None;
    }
    let out_len = groups * 3 + match rem {
        0 => 0,
        2 => 1,
        _ => 2,
    };
    if out_len > MAX_OSC52_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(out_len);
    let mut acc: u32 = 0;
    let mut n = 0;
    for &b in &input[..data_len] {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        n += 1;
        if n == 4 {
            out.push((acc >> 16) as u8);
            out.push((acc >> 8) as u8);
            out.push(acc as u8);
            acc = 0;
            n = 0;
        }
    }
    match n {
        0 => {}
        2 => out.push((acc >> 4) as u8),
        3 => {
            out.push((acc >> 10) as u8);
            out.push((acc >> 2) as u8);
        }
        _ => return None,
    }
    Some(out)
}

/// Stream state of one shell: the output of the running command (if any)
/// plus markers collected while parsing, in order.
pub struct Stream {
    pub current: Option<OutputBuffer>,
    pub in_alt: bool,
    /// DECSET 1000/1002/1003 reportados por el programa en curso.
    pub mouse_mode: MouseMode,
    /// DECSET ?1006 (codificación SGR en vez de X10).
    pub mouse_sgr: bool,
    /// DECSET ?1007 — rueda como flechas en pantalla alternativa (default on).
    pub alt_scroll: bool,
    pub markers: Vec<Marker>,
    /// Output of finished commands, one per `Marker::CommandEnd`, in order.
    pub finished: std::collections::VecDeque<OutputBuffer>,
    /// Filas del pty: cada bloque nuevo nace conociendo su pantalla.
    rows: u16,
    /// Paleta del tema, para responder consultas OSC 10/11/12/4.
    palette: Palette,
    /// Respuestas pendientes de escribir al pty (el parser no tiene el writer).
    pub replies: Vec<u8>,
    /// Texto recibido por OSC 52, pendiente de copiar al portapapeles.
    pending_clipboard: Option<String>,
    /// Llegó CSI 6n: el shell espera la posición del cursor (ConPTY la pide al
    /// arrancar y bloquea el shell hasta recibirla). La responde `Shell::poll`.
    pub cursor_query: bool,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            current: None,
            in_alt: false,
            mouse_mode: MouseMode::Off,
            mouse_sgr: false,
            alt_scroll: true,
            markers: Vec::new(),
            finished: std::collections::VecDeque::new(),
            rows: 0,
            palette: theme::by_name("Dark").palette(),
            replies: Vec::new(),
            cursor_query: false,
            pending_clipboard: None,
        }
    }
}

impl Stream {
    pub fn set_rows(&mut self, rows: u16) {
        self.rows = rows;
        if let Some(o) = self.current.as_mut() {
            o.set_screen_rows(rows as usize);
        }
    }

    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    /// Al terminar el comando (o salir de la pantalla alternativa) el terminal
    /// no debe quedar con reporte de mouse activado para el siguiente prompt.
    pub fn reset_mouse(&mut self) {
        self.mouse_mode = MouseMode::Off;
        self.mouse_sgr = false;
        self.alt_scroll = true;
    }

    /// Toma el texto pendiente de OSC 52, si un programa pidió copiar algo.
    pub fn take_clipboard(&mut self) -> Option<String> {
        self.pending_clipboard.take()
    }
}

pub struct Performer<'a> {
    pub s: &'a mut Stream,
}

impl Performer<'_> {
    fn out(&mut self) -> Option<&mut OutputBuffer> {
        if self.s.in_alt {
            return None;
        }
        self.s.current.as_mut()
    }
}

impl vte::Perform for Performer<'_> {
    fn print(&mut self, c: char) {
        if let Some(o) = self.out() {
            o.print(c);
        }
    }

    fn execute(&mut self, byte: u8) {
        if let Some(o) = self.out() {
            o.execute(byte);
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], bell_terminated: bool) {
        let s = |i: usize| -> String {
            params.get(i).map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default()
        };
        let palette = self.s.palette;
        match s(0).as_str() {
            "10" | "11" | "12" if s(1) == "?" => {
                let code: u8 = s(0).parse().unwrap_or(0);
                let color = match code {
                    10 => palette.foreground,
                    11 => palette.background,
                    _ => palette.accent,
                };
                self.s.replies.extend_from_slice(&osc_color_reply(code, color, bell_terminated));
            }
            "4" => {
                if s(2) == "?" {
                    if let Ok(i) = s(1).parse::<usize>() {
                        if i < 16 {
                            self.s.replies.extend_from_slice(&osc_color_reply(4, palette.ansi[i], bell_terminated));
                        }
                    }
                } else if s(1) == "?" {
                    for color in palette.ansi {
                        self.s.replies.extend_from_slice(&osc_color_reply(4, color, bell_terminated));
                    }
                }
            }
            "133" => match s(1).as_str() {
                "A" => self.s.markers.push(Marker::PromptStart),
                "C" => {
                    let mut buf = OutputBuffer::new();
                    buf.set_screen_rows(self.s.rows as usize);
                    self.s.current = Some(buf);
                    self.s.markers.push(Marker::CommandStart);
                }
                "D" => {
                    let code = s(2).parse().unwrap_or(0);
                    if let Some(buf) = self.s.current.take() {
                        self.s.finished.push_back(buf);
                        self.s.markers.push(Marker::CommandEnd(code));
                    }
                }
                _ => {}
            },
            "7" => {
                let url = s(1);
                if let Some(rest) = url.strip_prefix("file://") {
                    let path = match rest.find('/') {
                        Some(i) => &rest[i..],
                        None => rest,
                    };
                    self.s.markers.push(Marker::Cwd(percent_decode(path)));
                }
            }
            "6973" => {
                if s(1) == "git" {
                    self.s.markers.push(Marker::GitBranch(s(2)));
                }
            }
            "6974" => self.s.markers.push(Marker::NodeVersion(s(1))),
            "52" => {
                // `ESC ]52;<selección>;<base64> ST`: copia al portapapeles. Se
                // ignora la selección (c, p, vacía...) y la consulta `?`, para
                // no filtrar nunca el contenido actual del portapapeles.
                if s(2) != "?" {
                    if let Some(text) = decode_base64(s(2).as_bytes()) {
                        self.s.pending_clipboard = Some(String::from_utf8_lossy(&text).into_owned());
                    }
                }
            }
            "8" => {
                // OSC 8: hipervínculos. Formato: ESC ]8;<params>;<URI> ST
                // vte divide en ';', así que params = ["8", params..., URI...].
                // URI vacía (params[2] vacía) cierra el enlace actual.
                if let Some(o) = self.out() {
                    if s(2).is_empty() {
                        o.clear_link();
                    } else {
                        // La URI puede contener ';', así que se re-une params[2..]
                        let uri =
                            params[2..].iter().map(|b| String::from_utf8_lossy(b)).collect::<Vec<_>>().join(";");
                        o.set_link(&uri);
                    }
                }
            }
            "9" if s(1) == "4" => {
                if let Some(p) = crate::term::parse_progress(&s(2), &s(3)) {
                    self.s.markers.push(Marker::Progress(p));
                }
            }
            "0" | "2" => self.s.markers.push(Marker::Title(s(1))),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, intermediates: &[u8], _ignore: bool, action: char) {
        let flat: Vec<u16> = params.iter().map(|p| p.first().copied().unwrap_or(0)).collect();
        if intermediates == b"?" && (action == 'h' || action == 'l') {
            let on = action == 'h';
            if flat.iter().any(|&m| m == 1049 || m == 1047 || m == 47) {
                self.s.in_alt = on;
                self.s.markers.push(Marker::AltScreen(on));
                if !on {
                    self.s.reset_mouse();
                }
            }
            // Un mismo DECSET puede traer varios modos: ?1000;1006h.
            for &m in &flat {
                if let Some(mode) = MouseMode::from_mode(m) {
                    if on {
                        self.s.mouse_mode = mode;
                    } else if self.s.mouse_mode == mode {
                        self.s.mouse_mode = MouseMode::Off;
                    }
                } else {
                    match m {
                        1006 => self.s.mouse_sgr = on,
                        1007 => self.s.alt_scroll = on,
                        _ => {}
                    }
                }
            }
            return;
        }
        if action == 'n' && intermediates.is_empty() && flat == [6] {
            self.s.cursor_query = true;
            return;
        }
        if let Some(o) = self.out() {
            o.csi(&flat, intermediates, action);
        }
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(bytes: &[u8]) -> Stream {
        let mut st = Stream::default();
        let mut p = vte::Parser::new();
        p.advance(&mut Performer { s: &mut st }, bytes);
        st
    }

    #[test]
    fn carriage_return_overwrites() {
        let st = run(b"echo\x1b]133;C\x0710%\r50%\r\n\x1b[31mred\x1b[0m\n\x1b]133;D;0\x07");
        assert_eq!(st.finished[0].plain_text(), "50%\nred");
    }

    #[test]
    fn osc_9_4_progreso() {
        use crate::term::Progress::*;
        let st = run(
            b"\x1b]9;4;1;42\x07\x1b]9;4;2;80\x1b\\\x1b]9;4;3\x07\x1b]9;4;4;10\x07\x1b]9;4;1\x07\x1b]9;4;1;250\x07\x1b]9;4;0\x07\x1b]9;4;9;1\x07\x1b]9;hola\x07",
        );
        assert_eq!(
            st.markers,
            vec![
                Marker::Progress(Some(Normal(42))),
                Marker::Progress(Some(Error(80))),
                Marker::Progress(Some(Indeterminate)),
                Marker::Progress(Some(Paused(10))),
                Marker::Progress(Some(Indeterminate)),
                Marker::Progress(Some(Normal(100))),
                Marker::Progress(None),
            ]
        );
        assert_eq!(Normal(42).percent(), Some(42));
        assert_eq!(Indeterminate.percent(), None);
    }

    #[test]
    fn node_version_marker() {
        let st = run(b"\x1b]6974;v22.14.0\x07\x1b]6974;\x07");
        assert_eq!(
            st.markers,
            vec![Marker::NodeVersion("v22.14.0".into()), Marker::NodeVersion(String::new())]
        );
    }

    #[test]
    fn mouse_reporting_modes() {
        // Claude Code fullscreen: alt screen + 1000 + SGR en un solo DECSET.
        let st = run(b"\x1b[?1049h\x1b[?1000;1006h");
        assert!(st.in_alt);
        assert_eq!(st.mouse_mode, MouseMode::Press);
        assert!(st.mouse_sgr);
        assert!(st.alt_scroll); // 1007 arranca activo
        // Al salir (o al apagar 1000 y 1049) todo vuelve a Off.
        let st = run(b"\x1b[?1049h\x1b[?1000;1006h\x1b[?1000l\x1b[?1049l");
        assert!(!st.in_alt);
        assert_eq!(st.mouse_mode, MouseMode::Off);
        assert!(!st.mouse_sgr);
        // De vuelta a bytes: el mismo stream ya produce el reporte SGR.
        let st = run(b"\x1b[?1049h\x1b[?1000;1006h");
        let ms = crate::mouse::MouseState {
            mode: st.mouse_mode,
            sgr: st.mouse_sgr,
            in_alt: st.in_alt,
            alt_scroll: st.alt_scroll,
            app_cursor: false,
        };
        assert_eq!(crate::mouse::wheel_bytes(ms, true, 10, 3), b"\x1b[<64;10;3M");
        // Otros modos y combinaciones: 1002, 1003, 1007l.
        let st = run(b"\x1b[?1002h");
        assert_eq!(st.mouse_mode, MouseMode::ButtonEvent);
        let st = run(b"\x1b[?1002h\x1b[?1003h");
        assert_eq!(st.mouse_mode, MouseMode::AnyEvent);
        let st = run(b"\x1b[?1003h\x1b[?1002l");
        assert_eq!(st.mouse_mode, MouseMode::AnyEvent); // 1002l no apaga 1003
        let st = run(b"\x1b[?1049h\x1b[?1007l");
        assert!(!st.alt_scroll);
        let st = run(b"\x1b[?1049h\x1b[?1007l\x1b[?1049l");
        assert!(st.alt_scroll); // se restaura al salir
    }

    #[test]
    fn formato_de_respuesta_osc_es_rgb_de_cuatro_digitos() {
        let c = Color32::from_rgb(0x1a, 0x2b, 0x3c);
        assert_eq!(osc_color_reply(11, c, true), b"\x1b]11;rgb:1a1a/2b2b/3c3c\x07");
        assert_eq!(osc_color_reply(12, c, false), b"\x1b]12;rgb:1a1a/2b2b/3c3c\x1b\\");
    }

    #[test]
    fn consultas_de_color_responden_con_la_paleta() {
        let mut st = Stream::default();
        let pal = theme::by_name("Catppuccin Mocha").palette();
        st.set_palette(pal);
        let mut p = vte::Parser::new();
        p.advance(
            &mut Performer { s: &mut st },
            b"\x1b]11;?\x07\x1b]10;?\x1b\\\x1b]12;?\x07\x1b]4;1;?\x07",
        );
        let mut expected = Vec::new();
        expected.extend(osc_color_reply(11, pal.background, true));
        expected.extend(osc_color_reply(10, pal.foreground, false));
        expected.extend(osc_color_reply(12, pal.accent, true));
        expected.extend(osc_color_reply(4, pal.ansi[1], true));
        assert_eq!(st.replies, expected);
        assert_eq!(String::from_utf8_lossy(&st.replies), "\x1b]11;rgb:1e1e/1e1e/2e2e\x07\x1b]10;rgb:cdcd/d6d6/f4f4\x1b\\\x1b]12;rgb:aeae/cccc/fcfc\x07\x1b]4;rgb:f3f3/8b8b/a8a8\x07");
    }

    #[test]
    fn csi_6n_pide_la_posicion_del_cursor() {
        assert!(run(b"\x1b[6n").cursor_query);
        assert!(!run(b"\x1b[5n").cursor_query);
    }

    #[test]
    fn osc_52_guarda_hola_decodificado() {
        let mut st = run(b"\x1b]52;c;aG9sYQ==\x07");
        assert_eq!(st.take_clipboard(), Some("hola".into()));
    }

    #[test]
    fn osc_52_ignora_las_consultas_de_lectura() {
        let mut st = run(b"\x1b]52;c;?\x07");
        assert_eq!(st.take_clipboard(), None);
        assert!(st.replies.is_empty());
    }

    #[test]
    fn osc_52_con_terminador_st_guarda_hola() {
        let mut st = run(b"\x1b]52;c;aG9sYQ==\x1b\\");
        assert_eq!(st.take_clipboard(), Some("hola".into()));
    }

    #[test]
    fn osc_52_descarta_payloads_de_mas_de_un_mib() {
        let oversized = "A".repeat(1_398_104);
        let mut st = run(format!("\x1b]52;c;{oversized}\x07").as_bytes());
        assert_eq!(st.take_clipboard(), None);
    }

    #[test]
    fn decodificador_base64_acepta_padding_y_rechaza_basura() {
        assert_eq!(decode_base64(b"aG9sYQ=="), Some(b"hola".to_vec()));
        assert_eq!(decode_base64(b"YWRpb3M"), Some(b"adios".to_vec()));
        assert_eq!(decode_base64(b"a"), None);
        assert_eq!(decode_base64(b"****"), None);
    }

    #[test]
    fn osc_52_ultima_escritura_gana() {
        let mut st = run(b"\x1b]52;c;aG9sYQ==\x07\x1b]52;p;YWRpb3M=\x07");
        assert_eq!(st.take_clipboard(), Some("adios".into()));
    }

    #[test]
    fn markers() {
        let st = run(b"\x1b]133;C\x07\x1b]133;D;2\x07\x1b]7;file://host/Users/a%20b\x07\x1b]133;A\x07");
        assert_eq!(
            st.markers,
            vec![
                Marker::CommandStart,
                Marker::CommandEnd(2),
                Marker::Cwd("/Users/a b".into()),
                Marker::PromptStart
            ]
        );
    }

    /// Abre y cierra un hipervínculo OSC 8 con BEL; devuelve el buffer.
    fn run_buf(bytes: &[u8]) -> OutputBuffer {
        let mut st = Stream::default();
        st.current = Some(OutputBuffer::new());
        let mut p = vte::Parser::new();
        p.advance(&mut Performer { s: &mut st }, bytes);
        st.current.take().unwrap()
    }

    #[test]
    fn osc8_abre_y_cierra_con_bel() {
        // ESC]8;;https://example.com BEL texto ESC]8;; BEL
        let buf = run_buf(b"\x1b]8;;https://example.com\x07enlace\x1b]8;;\x07");
        let cells = &buf.lines[0];
        assert_eq!(cells.len(), 6);
        // Las 6 letras llevan linkSome(0).
        for c in cells {
            assert_eq!(c.style.link, Some(0), "celda {:?} perdió el enlace", c.ch);
        }
        assert_eq!(buf.links, vec!["https://example.com".to_string()]);
    }

    #[test]
    fn osc8_abre_y_cierra_con_terminador_st() {
        let buf = run_buf(b"\x1b]8;;https://a.com\x1b\\link\x1b]8;;\x1b\\");
        assert_eq!(buf.lines[0].len(), 4);
        for c in &buf.lines[0] {
            assert_eq!(c.style.link, Some(0));
        }
        assert_eq!(buf.links, vec!["https://a.com".to_string()]);
    }

    #[test]
    fn osc8_uri_con_punto_y_coma() {
        let buf = run_buf(b"\x1b]8;;https://a.com/x;y\x07ab\x1b]8;;\x07");
        assert_eq!(buf.links, vec!["https://a.com/x;y".to_string()]);
        assert_eq!(buf.lines[0][0].style.link, Some(0));
    }

    #[test]
    fn osc8_esquema_no_admitido_se_ignora_pero_cierra() {
        // Sin enlace previo: el esquema no admitido simplemente no crea nada.
        let buf = run_buf(b"\x1b]8;;ftp://x.com\x07ab\x1b]8;;\x07");
        assert!(buf.links.is_empty());
        assert_eq!(buf.lines[0][0].style.link, None);
        // Con un enlace ya abierto, el esquema no admitido no lo rompe...
        let buf = run_buf(b"\x1b]8;;https://a.com\x07ab\x1b]8;;ftp://x.com\x07cd");
        assert_eq!(buf.lines[0][0].style.link, Some(0));
        assert_eq!(buf.lines[0][2].style.link, Some(0));
        // ...y la URI vacía de después sí cierra el enlace.
        let buf = run_buf(b"\x1b]8;;https://a.com\x07ab\x1b]8;;ftp://x.com\x07cd\x1b]8;;\x07ef");
        assert_eq!(buf.lines[0][0].style.link, Some(0));
        assert_eq!(buf.lines[0][2].style.link, Some(0));
        assert_eq!(buf.lines[0][4].style.link, None);
    }

    #[test]
    fn osc8_sgr0_mantiene_el_enlace() {
        let buf = run_buf(b"\x1b]8;;https://a.com\x07\x1b[0mm\x1b]8;;\x07");
        assert_eq!(buf.lines[0][0].style.link, Some(0));
    }
}
