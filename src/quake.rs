//! Terminal desplegable: atajo global y geometría del desplegable.
//!
//! El núcleo registra un atajo del sistema, levanta la ventana cuando se
//! pulsa y la oculta cuando ya tiene el foco. La configuración en la interfaz
//! llegará en una iteración posterior.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

/// La app ya se mostró en el manejador del atajo (macOS); falta la geometría.
pub const SHOWN: u8 = 1;
/// La app ya se ocultó en el manejador del atajo (macOS).
pub const HIDDEN: u8 = 2;
/// Decidir en el hilo de la interfaz según el foco (Windows).
pub const BY_FOCUS: u8 = 3;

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

/// Alterna la app desde el manejador del atajo. Devuelve qué hizo.
#[cfg(target_os = "macos")]
fn toggle_native() -> u8 {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return BY_FOCUS;
    };
    let app = NSApplication::sharedApplication(mtm);
    if app.isActive() && !app.isHidden() {
        app.hide(None);
        HIDDEN
    } else {
        app.unhide(None);
        app.activateIgnoringOtherApps(true);
        SHOWN
    }
}

#[cfg(not(target_os = "macos"))]
fn toggle_native() -> u8 {
    BY_FOCUS
}

/// Atajos que se ofrecen en Configuración: (valor guardado, etiqueta).
#[cfg(target_os = "macos")]
pub const HOTKEY_CHOICES: &[(&str, &str)] = &[
    ("Alt+Space", "⌥Espacio"),
    ("Ctrl+Backquote", "⌃`"),
    ("F12", "F12"),
    ("Alt+Super+KeyT", "⌥⌘T"),
];
#[cfg(not(target_os = "macos"))]
pub const HOTKEY_CHOICES: &[(&str, &str)] = &[
    ("Alt+Space", "Alt+Espacio"),
    ("Ctrl+Backquote", "Ctrl+`"),
    ("F12", "F12"),
    ("Alt+Super+KeyT", "Alt+Win+T"),
];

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
    /// Pulsación pendiente: 0 nada, [`SHOWN`], [`HIDDEN`] o [`BY_FOCUS`].
    pub pending: Arc<AtomicU8>,
    pub error: Option<String>,
    saved: Option<(egui::Pos2, egui::Vec2)>,
}

impl Quake {
    /// Crea el manager, registra el atajo y escucha sus pulsaciones en un hilo.
    /// Con `enabled` en falso el manager queda creado pero sin atajo: el
    /// manejador del evento sólo puede instalarse una vez por proceso.
    pub fn new(ctx: &egui::Context, hotkey: &str, enabled: bool) -> Option<Self> {
        let manager = GlobalHotKeyManager::new().ok()?;
        let mut error = None;
        let current = if enabled {
            let hk = parse_hotkey(hotkey);
            match hk.map(|h| manager.register(h)) {
                Some(Ok(())) => hk,
                _ => {
                    error = Some(REGISTER_ERROR.to_string());
                    None
                }
            }
        } else {
            None
        };

        let pending = Arc::new(AtomicU8::new(0));
        let flag = Arc::clone(&pending);
        let ctx = ctx.clone();
        // En macOS el manejador corre en el hilo principal (evento de Carbon):
        // mostrar u ocultar ahí mismo funciona aunque la app esté oculta y
        // egui no esté pintando cuadros.
        GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
            if ev.state != HotKeyState::Pressed {
                return;
            }
            flag.store(toggle_native(), Ordering::SeqCst);
            ctx.request_repaint();
        }));

        Some(Self {
            manager,
            current,
            pending,
            error,
            saved: None,
        })
    }

    /// Quita el atajo registrado (interruptor apagado).
    pub fn disable(&mut self) {
        if let Some(old) = self.current.take() {
            let _ = self.manager.unregister(old);
        }
        self.error = None;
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
        // Sólo la primera vez: después la ventana ya está desplegada.
        if self.saved.is_none() {
            self.saved = Some((pos, size));
        }
    }

    /// Recupera la geometría guardada, si la hay.
    pub(crate) fn take_saved(&mut self) -> Option<(egui::Pos2, egui::Vec2)> {
        self.saved.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todas_las_opciones_se_interpretan() {
        for (v, _) in HOTKEY_CHOICES {
            assert!(parse_hotkey(v).is_some(), "{v}");
        }
    }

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