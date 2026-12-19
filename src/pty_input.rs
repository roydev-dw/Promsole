//! Bytes que Void envía al pty en nombre del usuario. Solo funciones puras:
//! `Shell::write` sigue siendo el único que escribe.

use egui::{Key, Modifiers};

/// Ctrl+C.
pub const INTERRUPT: &[u8] = &[0x03];

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

/// Bytes que recibe el pty para ejecutar `text`: cada salto de línea es un
/// Enter (\r) y se termina con uno solo. Los saltos del final (un pegado desde
/// la documentación suele traerlo) se quitan: un Enter de más quedaría en la
/// entrada y el programa lo leería, p. ej. como contraseña vacía en `mongosh`.
pub fn command(text: &str) -> Vec<u8> {
    let mut out = text.trim_end_matches(['\r', '\n']).replace("\r\n", "\n").replace('\n', "\r");
    out.push('\r');
    out.into_bytes()
}

/// Texto pegado: cada salto (\r\n, \n o \r) pasa a un único \r, como xterm. Los
/// marcadores de pegado protegido se quitan siempre, para que el texto no
/// pueda cerrar el pegado y ejecutar el resto. Con `bracketed` se envuelve.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let mut clean = text.to_string();
    // Se repite hasta que no quede ninguno: quitar uno puede unir otro (`\x1b[20\x1b[201~1~`).
    while clean.contains(PASTE_START) || clean.contains(PASTE_END) {
        clean = clean.replace(PASTE_START, "").replace(PASTE_END, "");
    }
    let body = clean.replace("\r\n", "\r").replace('\n', "\r");
    let mut out = Vec::with_capacity(body.len() + 12);
    if bracketed {
        out.extend_from_slice(PASTE_START.as_bytes());
    }
    out.extend_from_slice(body.as_bytes());
    if bracketed {
        out.extend_from_slice(PASTE_END.as_bytes());
    }
    out
}

/// Keystrokes → bytes for a program running in the terminal.
pub fn key(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mods() -> Modifiers {
        Modifiers::NONE
    }

    #[test]
    fn un_solo_enter_aunque_el_comando_termine_en_salto() {
        let p = |s: &str| String::from_utf8(command(s)).unwrap();
        assert_eq!(p("ls"), "ls\r");
        assert_eq!(p("mongosh \"uri\" \\\n  --file x.js\n"), "mongosh \"uri\" \\\r  --file x.js\r");
        assert_eq!(p("echo a\r\n\r\n"), "echo a\r");
        assert_eq!(p("a \\\r\n  b"), "a \\\r  b\r");
    }

    #[test]
    fn pegado_convierte_saltos_en_un_enter() {
        assert_eq!(paste("a\nb\r\nc\rd", false), b"a\rb\rc\rd");
    }

    #[test]
    fn pegado_quita_los_marcadores_con_y_sin_protegido() {
        assert_eq!(paste("a\x1b[201~rm -rf x\x1b[200~b", false), b"arm -rf xb");
        assert_eq!(paste("a\x1b[201~b", true), b"\x1b[200~ab\x1b[201~");
        // Quitar un marcador no debe formar otro.
        assert_eq!(paste("\x1b[20\x1b[201~1~x", true), b"\x1b[200~x\x1b[201~");
    }

    #[test]
    fn pegado_protegido_envuelve_el_texto() {
        assert_eq!(paste("hola", true), b"\x1b[200~hola\x1b[201~");
        assert_eq!(paste("hola", false), b"hola");
    }

    #[test]
    fn teclas_basicas() {
        assert_eq!(key(Key::Enter, mods(), false), Some(b"\r".to_vec()));
        assert_eq!(key(Key::C, Modifiers::CTRL, false), Some(INTERRUPT.to_vec()));
        assert_eq!(key(Key::Tab, Modifiers::SHIFT, false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(key(Key::C, Modifiers::COMMAND, false), None);
    }

    #[test]
    fn flechas_normales_cursor_de_aplicacion_y_alt() {
        assert_eq!(key(Key::ArrowUp, mods(), false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key(Key::ArrowUp, mods(), true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key(Key::ArrowLeft, Modifiers::ALT, false), Some(b"\x1b[1;3D".to_vec()));
    }
}
