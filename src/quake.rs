//! Terminal desplegable: atajo global y geometría del desplegable.
//!
//! El núcleo registra un atajo del sistema, levanta la ventana cuando se
//! pulsa y la oculta cuando ya tiene el foco. La configuración en la interfaz
//! llegará en una iteración posterior.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

/// Error que se muestra cuando el atajo no pudo registrarse.
pub const REGISTER_ERROR: &str = "No se pudo registrar el atajo; puede que otra app lo esté usando";

/// Interpreta un atajo escrito como "Alt+Space", "Ctrl+Backquote", "F12" o
/// "Alt+Super+KeyT". Devuelve `None` cuando no hay una única tecla válida.
pub fn parse_hotkey(s: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;
    for token in s.split('+').map(|t| t.trim()).filter(|t| !t.is_empty()) {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" | "option" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "super" | "cmd" | "command" | "meta" => mods |= Modifiers::SUPER,
            _ => {
                if key.is_some() {
                    return None;
                }
                let Some(code) = parse_code(token) else {
                    return None;
                };
                key = Some(code);
            }
        }
    }
    let key = key?;
    if mods.is_empty() {
        Some(HotKey::new(None, key))
    } else {
        Some(HotKey::new(Some(mods), key))
    }
}

fn parse_code(s: &str) -> Option<Code> {
    match s.to_ascii_lowercase().as_str() {
        "space" => Some(Code::Space),
        "backquote" | "`" => Some(Code::Backquote),
        "f12" => Some(Code::F12),
        "keyt" | "t" => Some(Code::KeyT),
        _ => None,
    }
}

/// Rectángulo del desplegable dentro del monitor: esquina superior izquierda
/// y mitad del alto del monitor.
pub fn dropdown_rect(monitor_w: f32, monitor_h: f32) -> (egui::Pos2, egui::Vec2) {
    (egui::pos2(0.0, 0.0), egui::vec2(monitor_w, monitor_h * 0.5))
}

/// Dueño del atajo global. `pending` se consulta cada cuadro desde el hilo de
/// la interfaz; `error` guarda el último fallo de registro.
pub struct Quake {
    manager: GlobalHotKeyManager,
    current: Option<HotKey>,
    pub pending: Arc<AtomicBool>,
    pub error: Option<String>,
    saved: Option<(egui::Pos2, egui::Vec2)>,
}

impl Quake {
    /// Crea el manager, registra el atajo y escucha sus pulsaciones en un hilo.
    pub fn new(ctx: &egui::Context, hotkey: &str) -> Option<Self> {
        let current = parse_hotkey(hotkey)?;
        let manager = GlobalHotKeyManager::new().ok()?;
        manager.register(current).ok()?;

        let pending = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&pending);
        let ctx = ctx.clone();
        std::thread::spawn(move || loop {
            if let Ok(ev) = GlobalHotKeyEvent::receiver().recv() {
                if ev.state == HotKeyState::Pressed {
                    flag.store(true, Ordering::SeqCst);
                    ctx.request_repaint();
                }
            }
        });

        Some(Self {
            manager,
            current: Some(current),
            pending,
            error: None,
            saved: None,
        })
    }

    /// Reemplaza el atajo actual, conservando el anterior si el nuevo falla.
    pub fn set_hotkey(&mut self, s: &str) {
        let Some(new) = parse_hotkey(s) else {
            self.error = Some(REGISTER_ERROR.to_string());
            return;
        };
        if let Some(old) = self.current {
            let _ = self.manager.unregister(old);
        }
        match self.manager.register(new) {
            Ok(()) => {
                self.current = Some(new);
                self.error = None;
            }
            Err(_) => {
                if let Some(old) = self.current {
                    let _ = self.manager.register(old);
                }
                self.error = Some(REGISTER_ERROR.to_string());
            }
        }
    }

    /// Geometría normal guardada antes de pasar a modo desplegable.
    pub(crate) fn save_current(&mut self, pos: egui::Pos2, size: egui::Vec2) {
        self.saved = Some((pos, size));
    }

    /// Recupera la geometría guardada, si la hay.
    #[allow(dead_code)]
    pub(crate) fn take_saved(&mut self) -> Option<(egui::Pos2, egui::Vec2)> {
        self.saved.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hotkey_acepta_atajos_del_nucleo() {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};

        assert_eq!(
            parse_hotkey("Alt+Space"),
            Some(HotKey::new(Some(Modifiers::ALT), Code::Space))
        );
        assert_eq!(
            parse_hotkey("Ctrl+Backquote"),
            Some(HotKey::new(Some(Modifiers::CONTROL), Code::Backquote))
        );
        assert_eq!(
            parse_hotkey("F12"),
            Some(HotKey::new(None, Code::F12))
        );
        assert_eq!(
            parse_hotkey("Alt+Super+KeyT"),
            Some(HotKey::new(
                Some(Modifiers::ALT | Modifiers::SUPER),
                Code::KeyT
            ))
        );
    }

    #[test]
    fn parse_hotkey_rechaza_entradas_invalidas() {
        assert!(parse_hotkey("").is_none());
        assert!(parse_hotkey("Alt").is_none());
        assert!(parse_hotkey("Alt+Foo").is_none());
        assert!(parse_hotkey("Space+F12").is_none());
    }

    #[test]
    fn dropdown_rect_ocupa_mitad_superior() {
        let (pos, size) = dropdown_rect(1280.0, 800.0);
        assert_eq!(pos, egui::pos2(0.0, 0.0));
        assert_eq!(size, egui::vec2(1280.0, 400.0));
    }
}