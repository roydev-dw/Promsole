//! Reporte de mouse para programas de terminal (xterm/iTerm).
//!
//! Modos DECSET que nos interesan: 1000 (press), 1002 (button-event),
//! 1003 (any-event), 1006 (codificación SGR) y 1007 (scroll alternativo).

/// Modo de reporte de mouse activado por el programa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// DECSET ?1000 — sólo presiones.
    Press,
    /// DECSET ?1002 — presiones, liberaciones y arrastre.
    ButtonEvent,
    /// DECSET ?1003 — además, movimiento sin botón.
    AnyEvent,
}

impl MouseMode {
    pub fn from_mode(mode: u16) -> Option<Self> {
        match mode {
            1000 => Some(Self::Press),
            1002 => Some(Self::ButtonEvent),
            1003 => Some(Self::AnyEvent),
            _ => None,
        }
    }

    pub fn is_on(self) -> bool {
        self != Self::Off
    }
}

/// Estado que decide qué bytes enviar. Se arma en `pane_ui` a partir del
/// `Stream` del panel y del flag de cursor application del propio vt100.
#[derive(Clone, Copy, Debug, Default)]
pub struct MouseState {
    pub mode: MouseMode,
    pub sgr: bool,
    pub in_alt: bool,
    /// DECSET ?1007 (por defecto activo, como iTerm/Terminal.app).
    pub alt_scroll: bool,
    /// DECCKM ?1 — flechas en modo aplicación (SS3).
    pub app_cursor: bool,
}

impl MouseState {
    /// Se usa en los puntos donde no hay panel (p.ej. tests): el scroll
    /// alternativo arranca activo.
    pub fn new(mode: MouseMode, sgr: bool, in_alt: bool, app_cursor: bool) -> Self {
        Self { mode, sgr, in_alt, alt_scroll: true, app_cursor }
    }
}

fn coord(v: u16) -> u8 {
    (32 + v).min(223) as u8
}

/// Codifica una rueda: botón 64 (arriba) / 65 (abajo), filas y columnas 1-based.
pub fn encode_wheel(up: bool, col: u16, row: u16, sgr: bool) -> Vec<u8> {
    let button = if up { 64 } else { 65 };
    if sgr {
        format!("\x1b[<{button};{col};{row}M").into_bytes()
    } else {
        vec![0x1b, b'[', b'M', 32 + button, coord(col), coord(row)]
    }
}

/// `button`: 0 izquierdo, 1 medio, 2 derecho. SGR usa `m` para liberar;
/// X10legacy codifica la liberación como botón 3.
pub fn encode_button(button: u8, press: bool, col: u16, row: u16, sgr: bool) -> Vec<u8> {
    let button = button.min(2);
    if sgr {
        let end = if press { b'M' } else { b'm' };
        format!("\x1b[<{button};{col};{row}{}", end as char).into_bytes()
    } else {
        let b = if press { button } else { 3 };
        vec![0x1b, b'[', b'M', 32 + b, coord(col), coord(row)]
    }
}

/// Código de botón para un evento de movimiento: 32 + botón presionado
/// (0 izquierdo, 1 medio, 2 derecho), o 32 + 3 si no hay ninguno.
fn motion_code(button: Option<u8>) -> u8 {
    32 + button.map(|b| b.min(2)).unwrap_or(3)
}

/// Codifica un reporte de movimiento del puntero sobre una celda (1-based).
///
/// SGR (DECSET ?1006): `CSI < code ; col ; row M`, con `code` = 32 + botón.
/// X10 (legacy): `CSI M` + (32 + code) + (32 + col) + (32 + row), con tope 223.
pub fn encode_motion(button: Option<u8>, col: u16, row: u16, sgr: bool) -> Vec<u8> {
    let code = motion_code(button);
    if sgr {
        format!("\x1b[<{code};{col};{row}M").into_bytes()
    } else {
        vec![0x1b, b'[', b'M', coord(u16::from(code)), coord(col), coord(row)]
    }
}

/// Decisión pura: qué bytes de movimiento mandar según el modo activo.
///
/// `AnyEvent` (?1003) reporta todo movimiento; `ButtonEvent` (?1002) sólo
/// cuando hay un botón presionado (arrastre); `Press` y `Off`, nada.
pub fn motion_bytes(
    mode: MouseMode,
    sgr: bool,
    pressed: Option<u8>,
    col: u16,
    row: u16,
) -> Vec<u8> {
    match mode {
        MouseMode::AnyEvent => encode_motion(pressed, col, row, sgr),
        MouseMode::ButtonEvent => {
            if pressed.is_some() {
                encode_motion(pressed, col, row, sgr)
            } else {
                Vec::new()
            }
        }
        MouseMode::Press | MouseMode::Off => Vec::new(),
    }
}

/// Decisión pura: qué bytes mandar para una línea de rueda sobre una celda.
///
/// 1. Si el programa pidió reporte de mouse → evento SGR/X10.
/// 2. Si no, en pantalla alternativa con ?1007 → flecha (SS3 si DECCKM).
/// 3. Fuera de esos casos → nada (egui hace su scroll de bloques normal).
pub fn wheel_bytes(state: MouseState, up: bool, col: u16, row: u16) -> Vec<u8> {
    if state.mode.is_on() {
        return encode_wheel(up, col, row, state.sgr);
    }
    if state.in_alt && state.alt_scroll {
        let c = if up { b'A' } else { b'B' };
        return if state.app_cursor { vec![0x1b, b'O', c] } else { vec![0x1b, b'[', c] };
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_sgr_arriba_abajo() {
        assert_eq!(encode_wheel(true, 10, 4, true), b"\x1b[<64;10;4M");
        assert_eq!(encode_wheel(false, 10, 4, true), b"\x1b[<65;10;4M");
    }

    #[test]
    fn wheel_x10_y_tope() {
        assert_eq!(encode_wheel(true, 1, 1, false), vec![0x1b, b'[', b'M', 96, 33, 33]);
        assert_eq!(encode_wheel(false, 300, 5, false), vec![0x1b, b'[', b'M', 97, 223, 37]);
    }

    #[test]
    fn boton_sgr_press_release() {
        assert_eq!(encode_button(0, true, 7, 3, true), b"\x1b[<0;7;3M");
        assert_eq!(encode_button(0, false, 7, 3, true), b"\x1b[<0;7;3m");
        assert_eq!(encode_button(2, true, 7, 3, true), b"\x1b[<2;7;3M");
    }

    #[test]
    fn boton_x10_release_es_boton_3() {
        assert_eq!(encode_button(0, true, 2, 2, false), vec![0x1b, b'[', b'M', 32, 34, 34]);
        assert_eq!(encode_button(1, false, 2, 2, false), vec![0x1b, b'[', b'M', 35, 34, 34]);
    }

    #[test]
    fn motion_sgr_sin_boton_y_con_boton() {
        assert_eq!(encode_motion(None, 13, 10, true), b"\x1b[<35;13;10M");
        assert_eq!(encode_motion(Some(0), 13, 10, true), b"\x1b[<32;13;10M");
        assert_eq!(encode_motion(Some(1), 4, 2, true), b"\x1b[<33;4;2M");
        assert_eq!(encode_motion(Some(2), 4, 2, true), b"\x1b[<34;4;2M");
        // Botón fuera de rango se normaliza a derecha, como encode_button.
        assert_eq!(encode_motion(Some(9), 1, 1, true), b"\x1b[<34;1;1M");
    }

    #[test]
    fn motion_x10_y_tope() {
        // 32 + código (35 sin botón → 67), 32 + columna, 32 + fila.
        assert_eq!(encode_motion(None, 1, 2, false), vec![0x1b, b'[', b'M', 67, 33, 34]);
        assert_eq!(encode_motion(Some(0), 13, 10, false), vec![0x1b, b'[', b'M', 64, 45, 42]);
        assert_eq!(encode_motion(Some(2), 300, 400, false), vec![0x1b, b'[', b'M', 66, 223, 223]);
    }

    #[test]
    fn motion_bytes_por_modo() {
        // 1003: siempre reporta, con o sin botón.
        assert_eq!(motion_bytes(MouseMode::AnyEvent, true, None, 5, 6), b"\x1b[<35;5;6M");
        assert_eq!(motion_bytes(MouseMode::AnyEvent, true, Some(0), 5, 6), b"\x1b[<32;5;6M");
        // 1002: sólo arrastre.
        assert!(motion_bytes(MouseMode::ButtonEvent, true, None, 5, 6).is_empty());
        assert_eq!(motion_bytes(MouseMode::ButtonEvent, true, Some(0), 5, 6), b"\x1b[<32;5;6M");
        // 1000 y Off: nunca movimiento.
        assert!(motion_bytes(MouseMode::Press, true, None, 5, 6).is_empty());
        assert!(motion_bytes(MouseMode::Press, true, Some(0), 5, 6).is_empty());
        assert!(motion_bytes(MouseMode::Off, true, None, 5, 6).is_empty());
        assert!(motion_bytes(MouseMode::Off, true, Some(0), 5, 6).is_empty());
    }

    #[test]
    fn wheel_bytes_cuatro_casos() {
        // 1) Mouse report + SGR.
        let s = MouseState::new(MouseMode::Press, true, true, false);
        assert_eq!(wheel_bytes(s, true, 5, 6), b"\x1b[<64;5;6M");
        // 2) Mouse report sin SGR (X10).
        let s = MouseState::new(MouseMode::ButtonEvent, false, false, false);
        assert_eq!(wheel_bytes(s, false, 5, 6), vec![0x1b, b'[', b'M', 97, 37, 38]);
        // 3) Sin mouse report, alt screen, ?1007 → flecha normal.
        let s = MouseState::new(MouseMode::Off, false, true, false);
        assert_eq!(wheel_bytes(s, true, 5, 6), b"\x1b[A");
        assert_eq!(wheel_bytes(s, false, 5, 6), b"\x1b[B");
        // 4) Igual pero con DECCKM (?1) → SS3.
        let s = MouseState::new(MouseMode::Off, false, true, true);
        assert_eq!(wheel_bytes(s, true, 5, 6), b"\x1bOA");
        assert_eq!(wheel_bytes(s, false, 5, 6), b"\x1bOB");
        // Y sin nada activo: el scroll sigue siendo de egui.
        let s = MouseState::new(MouseMode::Off, false, false, false);
        assert!(wheel_bytes(s, true, 5, 6).is_empty());
        let s = MouseState { mode: MouseMode::Off, sgr: false, in_alt: true, alt_scroll: false, app_cursor: false };
        assert!(wheel_bytes(s, true, 5, 6).is_empty());
    }
}
