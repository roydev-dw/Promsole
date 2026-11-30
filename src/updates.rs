//! Aviso de nuevas versiones: consulta la última release en GitHub (con el
//! `curl` del sistema), decide cómo se instaló la app y dibuja el aviso.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, vec2};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::shell::data_dir;
use crate::theme;
use crate::widgets;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const API_URL: &str = "https://api.github.com/repos/roydev-dw/Promsole/releases/latest";
const RELEASES_URL: &str = "https://github.com/roydev-dw/Promsole/releases";
const DAY_SECS: i64 = 24 * 60 * 60;
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(5);
const RETRY_AFTER_ERROR: Duration = Duration::from_secs(60 * 60);

// ------------------------------------------------------------ versiones

/// "v1.2.3", "1.2.3-beta.1" o "1.2" → [1, 2, 3]. El prerelease se ignora.
pub fn parse_version(s: &str) -> Option<[u64; 3]> {
    let core = s.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut out = [0u64; 3];
    let mut n = 0;
    for part in core.split('.') {
        if n == 3 {
            return None;
        }
        out[n] = part.parse().ok()?;
        n += 1;
    }
    if n == 0 { None } else { Some(out) }
}

/// `true` si `latest` es estrictamente mayor que `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

// ------------------------------------------------------------ release

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub notes: String,
}

/// Extrae lo que usamos de la respuesta de `releases/latest`.
pub fn parse_release(json: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    parse_version(&version)?;
    let url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .unwrap_or(RELEASES_URL)
        .to_string();
    let notes = v
        .get("body")
        .and_then(|b| b.as_str())
        .unwrap_or("")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    Some(Release { version, url, notes })
}

fn fetch_latest() -> Result<Release, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "8",
        "-H",
        "Accept: application/vnd.github+json",
        API_URL,
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    hide_console(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("curl falló".into());
    }
    parse_release(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "respuesta inválida".into())
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

// ------------------------------------------------- método de instalación

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Homebrew,
    Scoop,
    Npm,
    Winget,
    Manual,
}

impl Method {
    /// Comando que actualiza la app; `None` si hay que abrir la página.
    pub fn command(self) -> Option<&'static str> {
        match self {
            Method::Homebrew => Some("brew upgrade --cask roydev-dw/tap/promsole"),
            Method::Scoop => Some("scoop update promsole"),
            Method::Npm => Some("npm i -g promsole@latest"),
            Method::Winget => Some("winget upgrade roydev-dw.Promsole"),
            Method::Manual => None,
        }
    }
}

/// Decide el método a partir de la ruta del ejecutable y de si existe el
/// directorio Caskroom de Promsole. Función pura.
pub fn method_from(exe: &str, caskroom_exists: bool) -> Method {
    let p = exe.replace('\\', "/").to_lowercase();
    if p.contains("/scoop/apps/promsole/") {
        Method::Scoop
    } else if p.contains("node_modules/promsole/vendor") {
        Method::Npm
    } else if p.contains("/winget/packages/") {
        Method::Winget
    } else if caskroom_exists {
        Method::Homebrew
    } else {
        Method::Manual
    }
}

pub fn detect_method() -> Method {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let cask = ["/opt/homebrew/Caskroom/promsole", "/usr/local/Caskroom/promsole"]
        .iter()
        .any(|p| Path::new(p).is_dir());
    method_from(&exe, cask)
}

/// Abre una URL https en el navegador predeterminado.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    hide_console(&mut cmd);
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

// ------------------------------------------------------------ estado

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    last_check: i64,
    dismissed: String,
    latest: Option<Release>,
}

pub struct State {
    /// Versión nueva conocida (puede estar descartada).
    pub available: Option<Release>,
    pub dismissed: String,
    last_check: i64,
    /// Resultado de «Buscar ahora» para mostrarlo en Configuración.
    pub status: Option<String>,
    /// Ya se lanzó el comando de actualización en una pestaña.
    pub update_started: bool,
    /// `--fake-update`: simula esa versión, sin red.
    pub fake: Option<String>,
    offline: bool,
    persist: bool,
    started: Instant,
    rx: Option<Receiver<Result<Release, String>>>,
    manual: bool,
    backoff_until: Option<Instant>,
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

impl State {
    /// `offline`: capturas de pantalla, sin red. `persist`: guarda en disco.
    pub fn load(offline: bool, persist: bool) -> Self {
        let saved: Saved = crate::model::load_json(&data_dir().join("updates.json"));
        let available = saved.latest.filter(|r| is_newer(&r.version, CURRENT));
        Self {
            available,
            dismissed: saved.dismissed,
            last_check: saved.last_check,
            status: None,
            update_started: false,
            fake: None,
            offline,
            persist,
            started: Instant::now(),
            rx: None,
            manual: false,
            backoff_until: None,
        }
    }

    pub fn set_fake(&mut self, version: String) {
        self.fake = Some(version);
        self.apply_fake();
    }

    fn apply_fake(&mut self) {
        if let Some(v) = &self.fake {
            self.available = Some(Release {
                version: v.clone(),
                url: RELEASES_URL.to_string(),
                notes: "Novedades de prueba.".into(),
            });
        }
    }

    fn save(&self) {
        if !self.persist {
            return;
        }
        crate::model::save_json(
            &data_dir().join("updates.json"),
            &Saved {
                last_check: self.last_check,
                dismissed: self.dismissed.clone(),
                latest: self.available.clone(),
            },
        );
    }

    /// Versión nueva que hay que avisar (no descartada).
    pub fn visible(&self) -> Option<&Release> {
        self.available
            .as_ref()
            .filter(|r| is_newer(&r.version, CURRENT) && r.version != self.dismissed)
    }

    pub fn dismiss(&mut self) {
        if let Some(r) = &self.available {
            self.dismissed = r.version.clone();
        }
        self.update_started = false;
        self.save();
    }

    /// Fuerza la revisión (botón «Buscar ahora»).
    pub fn check_now(&mut self, ctx: &egui::Context) {
        self.manual = true;
        if self.fake.is_some() {
            self.apply_fake();
            self.finish_manual_status();
            return;
        }
        if self.rx.is_none() {
            self.status = Some("Buscando…".into());
            self.spawn(ctx);
        }
    }

    fn spawn(&mut self, ctx: &egui::Context) {
        if self.offline {
            self.status = Some("Sin conexión en este modo.".into());
            self.manual = false;
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest());
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    fn finish_manual_status(&mut self) {
        self.status = Some(match &self.available {
            Some(r) if is_newer(&r.version, CURRENT) => {
                self.dismissed.clear();
                format!("Hay una versión nueva: {}", r.version)
            }
            _ => format!("Tienes la última versión ({CURRENT})"),
        });
        self.manual = false;
    }

    /// Se llama en cada cuadro: recoge el resultado y lanza la revisión diaria.
    pub fn tick(&mut self, ctx: &egui::Context, enabled: bool) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(rel)) => {
                    self.rx = None;
                    self.last_check = now_secs();
                    self.available = if is_newer(&rel.version, CURRENT) { Some(rel) } else { None };
                    if self.manual {
                        self.finish_manual_status();
                    }
                    self.save();
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.backoff_until = Some(Instant::now() + RETRY_AFTER_ERROR);
                    if self.manual {
                        self.status = Some("No se pudo consultar. Revisa tu conexión.".into());
                        self.manual = false;
                    }
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let backed_off = self.backoff_until.is_some_and(|t| Instant::now() < t);
        if self.rx.is_none()
            && enabled
            && !self.offline
            && self.fake.is_none()
            && !backed_off
            && self.started.elapsed() >= FIRST_CHECK_DELAY
            && now_secs() - self.last_check >= DAY_SECS
        {
            self.spawn(ctx);
        }
        // Despierta de vez en cuando aunque la app esté quieta.
        ctx.request_repaint_after(Duration::from_secs(30));
    }
}

// ------------------------------------------------------------ aviso

enum Click {
    Update,
    Notes,
    Dismiss,
}

fn pill(
    ui: &mut egui::Ui,
    app: &App,
    r: Rect,
    label: &str,
    primary: bool,
    id: &str,
) -> bool {
    let th = &app.theme;
    let font = app.ui_font(-1.0);
    let color = if primary {
        widgets::readable_on(th.accent, th.background)
    } else {
        th.foreground
    };
    let resp = ui
        .interact(r, Id::new(("update_toast", id)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let bg = if primary {
        if resp.hovered() { theme::mix(th.accent, Color32::WHITE, 0.15) } else { th.accent }
    } else if resp.hovered() {
        theme::mix(widgets::nvim_float_bg(th), th.foreground, 0.10)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 6.0, bg);
    if !primary {
        ui.painter()
            .rect_stroke(r, 6.0, Stroke::new(1.0, th.border()), StrokeKind::Inside);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, color);
    resp.clicked()
}

/// Dibuja el aviso flotante abajo a la derecha del área de bloques, sobre el
/// separador del input.
pub fn toast(app: &mut App, ctx: &egui::Context) {
    let Some(rel) = app.updates.visible().cloned() else { return };
    let started = app.updates.update_started;
    let th = app.theme.clone();
    const MARGIN: f32 = 16.0;
    const PAD: f32 = 16.0;
    const BTN_H: f32 = 26.0;
    const BTN_GAP: f32 = 8.0;
    let width = 340.0_f32.min((app.main_rect.width() - 2.0 * MARGIN).max(200.0));
    let title_font = app.ui_bold(0.0);
    let sub_font = app.ui_font(-1.0);
    let title = format!("Promsole {} disponible", rel.version);
    let sub = if started {
        "Cuando termine, cierra y vuelve a abrir Promsole".to_string()
    } else {
        format!("Tienes la versión {CURRENT}")
    };
    let inner_w = width - PAD * 2.0;
    let labels: Vec<(&str, bool, &str, Click)> = if started {
        vec![("Ver novedades", false, "notes", Click::Notes), ("Cerrar", false, "later", Click::Dismiss)]
    } else {
        vec![
            ("Actualizar", true, "go", Click::Update),
            ("Ver novedades", false, "notes", Click::Notes),
            ("Más tarde", false, "later", Click::Dismiss),
        ]
    };
    let (title_h, sub_galley, widths) = ctx.fonts_mut(|f| {
        let t = f.layout_no_wrap(title.clone(), title_font.clone(), th.foreground).size().y;
        let g = f.layout(sub.clone(), sub_font.clone(), th.muted(), inner_w - 20.0);
        let w: Vec<f32> = labels
            .iter()
            .map(|(l, ..)| {
                f.layout_no_wrap(l.to_string(), sub_font.clone(), th.foreground).size().x + 20.0
            })
            .collect();
        (t, g, w)
    });
    let height = PAD * 2.0 + title_h + 4.0 + sub_galley.size().y + 12.0 + BTN_H;
    let bottom = app
        .blocks_bottom
        .unwrap_or(app.main_rect.bottom() - 52.0)
        .min(app.main_rect.bottom())
        - MARGIN;
    let pos = Pos2::new(app.main_rect.right() - MARGIN - width, bottom - height);
    let mut click = None;
    egui::Area::new(Id::new("update_toast"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            widgets::float_shadow(ui.painter(), outer, 6.0);
            let _ = widgets::float_frame(ui, app, outer, None, true);
            let x = outer.left() + PAD;
            let mut y = outer.top() + PAD;
            ui.painter().text(
                Pos2::new(x, y),
                Align2::LEFT_TOP,
                &title,
                title_font.clone(),
                th.foreground,
            );
            // x de cerrar, arriba a la derecha (misma acción que «Más tarde»).
            let close = Rect::from_center_size(
                Pos2::new(outer.right() - PAD - 7.0, y + title_h / 2.0),
                vec2(20.0, 20.0),
            );
            let cr = ui
                .interact(close, Id::new(("update_toast", "x")), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let cc = if cr.hovered() { th.foreground } else { th.muted() };
            let h = 4.0;
            let st = Stroke::new(1.3, cc);
            let c = close.center();
            ui.painter().line_segment([c + vec2(-h, -h), c + vec2(h, h)], st);
            ui.painter().line_segment([c + vec2(-h, h), c + vec2(h, -h)], st);
            if cr.clicked() {
                click = Some(Click::Dismiss);
            }
            y += title_h + 4.0;
            ui.painter().galley(Pos2::new(x, y), sub_galley.clone(), th.muted());
            y += sub_galley.size().y + 12.0;
            // Botones alineados a la derecha, de derecha a izquierda.
            let mut right = outer.right() - PAD;
            for (i, (label, primary, id, action)) in labels.into_iter().enumerate().rev() {
                let r = Rect::from_min_size(Pos2::new(right - widths[i], y), vec2(widths[i], BTN_H));
                if pill(ui, app, r, label, primary, id) {
                    click = Some(action);
                }
                right = r.left() - BTN_GAP;
            }
        });
    match click {
        Some(Click::Update) => app.start_update(ctx),
        Some(Click::Notes) => open_url(&rel.url),
        Some(Click::Dismiss) => app.updates.dismiss(),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_versiones() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("basura", "0.1.1"));
    }

    #[test]
    fn ignora_prerelease() {
        assert_eq!(parse_version("1.2.3-beta.1"), Some([1, 2, 3]));
        assert!(!is_newer("0.1.1-rc1", "0.1.1"));
        assert_eq!(parse_version("1.2"), Some([1, 2, 0]));
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn detecta_metodo() {
        assert_eq!(method_from("/Applications/Promsole.app/x", true), Method::Homebrew);
        assert_eq!(method_from("/Applications/Promsole.app/x", false), Method::Manual);
        assert_eq!(
            method_from(r"C:\Users\a\scoop\apps\promsole\current\promsole.exe", false),
            Method::Scoop
        );
        assert_eq!(
            method_from("/usr/lib/node_modules/promsole/vendor/promsole", false),
            Method::Npm
        );
        assert_eq!(
            method_from(r"C:\x\node_modules\promsole\vendor\promsole.exe", false),
            Method::Npm
        );
        assert_eq!(
            method_from(r"C:\Users\a\AppData\Local\Microsoft\WinGet\Packages\x\p.exe", false),
            Method::Winget
        );
    }

    #[test]
    fn parsea_release() {
        let j = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/a/b/releases/tag/v0.2.0","body":"Novedades\n\n- Uno\n- Dos"}"#;
        let r = parse_release(j).unwrap();
        assert_eq!(r.version, "0.2.0");
        assert!(r.url.starts_with("https://"));
        assert_eq!(r.notes, "Novedades\n- Uno\n- Dos");
        assert!(parse_release("{}").is_none());
    }

    /// Consulta real a GitHub: `cargo test --release -- --ignored red_real`.
    #[test]
    #[ignore]
    fn red_real() {
        let r = fetch_latest().expect("consulta");
        println!("tag publicado: {} {}", r.version, r.url);
        assert!(parse_version(&r.version).is_some());
    }
}
