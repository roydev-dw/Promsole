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
const API_URL: &str = "https://api.github.com/repos/roydev-dw/void-rift-releases/releases/latest";
pub const RELEASES_URL: &str = "https://github.com/roydev-dw/void-rift-releases/releases";
/// Página web de la última release: redirige al tag real y no consume la cuota
/// de la API (60 consultas por hora e IP, que una oficina comparte).
const LATEST_WEB_URL: &str = "https://github.com/roydev-dw/void-rift-releases/releases/latest";
/// Novedades en markdown, servidas por raw.githubusercontent (sin cuota).
const CHANGELOG_URL: &str = "https://raw.githubusercontent.com/roydev-dw/void-rift-releases/main/CHANGELOG.md";
/// Sumidero de `curl -o` para descartar el cuerpo de la redirección.
#[cfg(windows)]
const NULL_SINK: &str = "NUL";
#[cfg(not(windows))]
const NULL_SINK: &str = "/dev/null";
/// Cada cuánto consultar si hay versión nueva: 10 minutos.
const CHECK_EVERY_SECS: i64 = 10 * 60;
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(5);
const DISK_POLL: Duration = Duration::from_secs(5);
/// Revisión del disco cuando nadie presionó «Actualizar» (p. ej. `brew upgrade` a mano).
const IDLE_DISK_POLL: Duration = Duration::from_secs(60);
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

// ------------------------------------------- versión instalada en disco

/// Extrae `CFBundleShortVersionString` del texto de un Info.plist XML.
pub fn plist_version(text: &str) -> Option<String> {
    let after = text.split("<key>CFBundleShortVersionString</key>").nth(1)?;
    let start = after.find("<string>")? + "<string>".len();
    let end = after[start..].find("</string>")? + start;
    let v = after[start..end].trim();
    parse_version(v)?;
    Some(v.to_string())
}

/// Si la versión en disco es más nueva que la que corre, la devuelve.
pub fn restart_decision(disk: Option<&str>, running: &str) -> Option<String> {
    let d = disk?;
    is_newer(d, running).then(|| d.to_string())
}

/// Directorio `.app` de la app en ejecución (solo macOS).
pub fn bundle_path() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// Cada cuánto revisar el disco: rápido si se espera una actualización,
/// lento si hay bundle (macOS), nunca si no hay bundle.
fn disk_poll_interval(watching: bool, has_bundle: bool) -> Option<Duration> {
    if watching {
        Some(DISK_POLL)
    } else if has_bundle {
        Some(IDLE_DISK_POLL)
    } else {
        None
    }
}

/// Versión del bundle que hay ahora en disco (puede ser más nueva que la que corre).
pub fn disk_version() -> Option<String> {
    let plist = bundle_path()?.join("Contents/Info.plist");
    plist_version(&std::fs::read_to_string(plist).ok()?)
}

/// Relanza la app desacoplada (tras 1 s) abriendo una instancia nueva.
pub fn spawn_relaunch() -> bool {
    let Some(app) = bundle_path() else { return false };
    let path = app.to_string_lossy().replace('\'', "'\\''");
    Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("sleep 1; open -n '{path}'"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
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

/// Versión del tag al que apunta `releases/latest`: la URL acaba en
/// `/releases/tag/vX.Y.Z` (la `v` inicial es opcional). `None` si la URL no
/// tiene esa forma o la versión no es válida.
pub fn parse_latest_redirect(location: &str) -> Option<String> {
    let (_, tag) = location.trim().trim_end_matches('/').rsplit_once("/releases/tag/")?;
    let tag = tag.trim();
    if tag.is_empty() || tag.contains('/') {
        return None;
    }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    parse_version(&version)?;
    Some(version)
}

/// Notas de la versión `version` del CHANGELOG: las líneas no vacías de su
/// sección `## <version>`, recortadas, hasta la siguiente `## ` y con un máximo
/// de 6 líneas (la misma forma que las notas de `parse_release`).
pub fn changelog_notes(md: &str, version: &str) -> String {
    let wanted = version.trim().trim_start_matches(['v', 'V']);
    let mut out: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in md.lines() {
        let t = line.trim();
        if let Some(heading) = t.strip_prefix("## ") {
            inside = heading.trim().trim_start_matches(['v', 'V']) == wanted;
            continue;
        }
        if inside && !t.is_empty() {
            out.push(t);
        }
    }
    out.truncate(6);
    out.join("\n")
}

/// Ejecuta `curl` con estos argumentos y devuelve su salida estándar (texto).
/// Oculta la consola en Windows; el tiempo máximo lo pone quien llama.
pub(crate) fn curl(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn fetch_latest() -> Result<Release, String> {
    // Vía principal: el endpoint web no tiene cuota por IP (a diferencia de la
    // API, limitada a 60 consultas/hora que una oficina comparte).
    if let Some(r) = fetch_latest_web() {
        return Ok(r);
    }
    // Alternativa: la API de GitHub (solo si el endpoint web falla).
    fetch_latest_api().ok_or_else(|| "GitHub no respondió".into())
}

/// Sigue la redirección de `releases/latest` para sacar el tag publicado y
/// toma las novedades del CHANGELOG (si se puede; si no, sin notas).
fn fetch_latest_web() -> Option<Release> {
    let redirect = curl(&[
        "-sS",
        "--max-time",
        "8",
        "-o",
        NULL_SINK,
        "-w",
        "%{redirect_url}",
        LATEST_WEB_URL,
    ])
    .ok()?;
    let version = parse_latest_redirect(&redirect)?;
    let url = format!("{RELEASES_URL}/tag/v{version}");
    let notes = curl(&["-sSL", "--max-time", "8", CHANGELOG_URL])
        .ok()
        .map(|md| changelog_notes(&md, &version))
        .unwrap_or_default();
    Some(Release { version, url, notes })
}

/// Última release por la API de GitHub (con cuota de 60 consultas/hora por IP).
fn fetch_latest_api() -> Option<Release> {
    let json = curl(&[
        "-fsSL",
        "--max-time",
        "8",
        "-H",
        "Accept: application/vnd.github+json",
        API_URL,
    ])
    .ok()?;
    parse_release(&json)
}

/// Sin esto, cada proceso hijo abre una consola que parpadea (la app no tiene consola en release).
#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
pub(crate) fn hide_console(_cmd: &mut Command) {}

// ------------------------------------------------- método de instalación

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Homebrew,
    Scoop,
    ScoopLegacy,
    Npm,
    Winget,
    Manual,
}

impl Method {
    /// Comando que actualiza la app; `None` si hay que abrir la página.
    pub fn command(self) -> Option<&'static str> {
        match self {
            Method::Homebrew => Some("brew update && brew upgrade --cask roydev-dw/tap/void-rift"),
            Method::Scoop => Some("scoop update void-rift"),
            // Instalado con el manifiesto antiguo: Scoop sigue en apps/promsole.
            Method::ScoopLegacy => Some("scoop update promsole"),
            Method::Npm => Some("npm i -g void-rift@latest"),
            Method::Winget => Some("winget upgrade roydev-dw.VoidRift"),
            Method::Manual => None,
        }
    }
}

/// Decide el método a partir de la ruta del ejecutable y de si existe el
/// directorio Caskroom de Void (o el antiguo de Promsole). Función pura.
pub fn method_from(exe: &str, caskroom_exists: bool) -> Method {
    let p = exe.replace('\\', "/").to_lowercase();
    if p.contains("/scoop/apps/void-rift/") {
        Method::Scoop
    } else if p.contains("/scoop/apps/promsole/") {
        Method::ScoopLegacy
    } else if p.contains("node_modules/void-rift/vendor") || p.contains("node_modules/promsole/vendor") {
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
    let cask = [
        "/opt/homebrew/Caskroom/void-rift",
        "/usr/local/Caskroom/void-rift",
        "/opt/homebrew/Caskroom/promsole",
        "/usr/local/Caskroom/promsole",
    ]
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
    /// La última consulta falló (sin conexión, etc.).
    pub failed: bool,
    persist: bool,
    started: Instant,
    rx: Option<Receiver<Result<Release, String>>>,
    manual: bool,
    backoff_until: Option<Instant>,
    /// Versión ya instalada en disco, pendiente de reiniciar para usarla.
    pub restart_pending: Option<String>,
    pub restart_dismissed: bool,
    /// Se revisa el bundle en disco cada ~5 s (tras pulsar Actualizar).
    pub watching: bool,
    /// `--fake-restart`: el botón se muestra aunque no haya bundle.
    pub fake_restart: bool,
    /// `--auto-restart-test`: reinicia solo al detectar la versión nueva.
    pub auto_restart: bool,
    last_disk_check: Option<Instant>,
    /// Aviso (ver `notice_key`) y si sale el flotante: solo si llegó con Void
    /// como ventana activa; si no, queda solo en la campanita.
    toast_decision: Option<(String, bool)>,
    /// Aviso que ya se vio (en la campanita o en el flotante): el punto de
    /// la campanita deja de rebotar.
    pub notice_seen: Option<String>,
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
            failed: false,
            persist,
            started: Instant::now(),
            rx: None,
            manual: false,
            backoff_until: None,
            restart_pending: None,
            restart_dismissed: false,
            watching: false,
            fake_restart: false,
            auto_restart: false,
            last_disk_check: None,
            toast_decision: None,
            notice_seen: None,
        }
    }

    pub fn set_fake_restart(&mut self, version: String) {
        self.restart_pending = Some(version);
        self.fake_restart = true;
    }

    /// Se puede relanzar la app (bundle de macOS, o simulación).
    pub fn can_restart(&self) -> bool {
        bundle_path().is_some() || (self.fake_restart && cfg!(target_os = "macos"))
    }

    fn check_disk(&mut self) {
        self.last_disk_check = Some(Instant::now());
        if let Some(v) = restart_decision(disk_version().as_deref(), CURRENT) {
            self.restart_pending = Some(v);
            self.restart_dismissed = false;
            self.watching = false;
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

    /// Versión nueva conocida, aunque el aviso se haya descartado.
    pub fn pending(&self) -> Option<&Release> {
        self.available.as_ref().filter(|r| is_newer(&r.version, CURRENT))
    }

    /// Identifica el aviso actual: «instalada» y «disponible» de la misma
    /// versión son avisos distintos.
    pub fn notice_key(&self) -> Option<String> {
        match (&self.restart_pending, self.pending()) {
            (Some(v), _) => Some(format!("instalada {v}")),
            (None, Some(r)) => Some(format!("disponible {}", r.version)),
            (None, None) => None,
        }
    }

    /// Hay una consulta en curso.
    pub fn checking(&self) -> bool {
        self.rx.is_some()
    }

    pub fn last_check(&self) -> i64 {
        self.last_check
    }

    pub fn dismiss(&mut self) {
        if self.restart_pending.is_some() {
            self.restart_dismissed = true;
            return;
        }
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
        self.failed = false;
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

    /// Se llama en cada cuadro: recoge el resultado y lanza la revisión periódica.
    pub fn tick(&mut self, ctx: &egui::Context, enabled: bool) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(rel)) => {
                    self.rx = None;
                    self.failed = false;
                    self.last_check = now_secs();
                    self.available = if is_newer(&rel.version, CURRENT) { Some(rel) } else { None };
                    if self.manual {
                        self.finish_manual_status();
                    }
                    self.save();
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.failed = true;
                    self.backoff_until = Some(Instant::now() + RETRY_AFTER_ERROR);
                    if self.manual {
                        self.status = Some("No se pudo consultar GitHub. Intenta más tarde.".into());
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
            && now_secs() - self.last_check >= CHECK_EVERY_SECS
        {
            self.spawn(ctx);
        }
        if self.restart_pending.is_none() {
            if let Some(every) = disk_poll_interval(self.watching, bundle_path().is_some()) {
                let due = self.last_disk_check.is_none_or(|t| t.elapsed() >= every);
                if due {
                    self.check_disk();
                }
                ctx.request_repaint_after(every);
            }
        }
        // Despierta de vez en cuando aunque la app esté quieta.
        ctx.request_repaint_after(Duration::from_secs(30));
    }
}

// ------------------------------------------------------------ aviso

/// Cuadros de gracia al abrir: macOS avisa del foco de la ventana un poco
/// después del primer cuadro.
pub const FOCUS_GRACE_FRAMES: u32 = 30;

/// Decide una sola vez por aviso si sale el flotante: sí cuando llega con la
/// ventana activa; si llegó sin foco, ese aviso se ve solo en la campanita.
fn toast_decision(prev: Option<&(String, bool)>, key: &str, focused: bool) -> (String, bool) {
    match prev {
        Some((k, show)) if k == key => (k.clone(), *show),
        _ => (key.to_string(), focused),
    }
}

enum Click {
    Restart,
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
        theme::mix(th.surface(), th.foreground, 0.10)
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
    let restart = app.updates.restart_pending.clone().filter(|_| !app.updates.restart_dismissed);
    let rel = match (&restart, app.updates.visible().cloned()) {
        (Some(v), _) => Release { version: v.clone(), url: RELEASES_URL.into(), notes: String::new() },
        (None, Some(r)) => r,
        (None, None) => return,
    };
    if app.frames < FOCUS_GRACE_FRAMES {
        return;
    }
    let Some(key) = app.updates.notice_key() else { return };
    // Las capturas (`offline`) no tienen foco: cuentan como ventana activa.
    let focused = app.updates.offline || ctx.input(|i| i.focused);
    let decision = toast_decision(app.updates.toast_decision.as_ref(), &key, focused);
    let show = decision.1;
    app.updates.toast_decision = Some(decision);
    // Con la campanita abierta el aviso ya está ahí: no se repite abajo.
    if !show || app.bell_open {
        return;
    }
    app.updates.notice_seen = Some(key);
    let can_restart = app.updates.can_restart();
    let started = app.updates.update_started;
    let th = app.theme.clone();
    const MARGIN: f32 = 16.0;
    const PAD: f32 = 16.0;
    const BTN_H: f32 = 26.0;
    const BTN_GAP: f32 = 8.0;
    let width = 340.0_f32.min((app.main_rect.width() - 2.0 * MARGIN).max(200.0));
    let title_font = app.ui_bold(0.0);
    let sub_font = app.ui_font(-1.0);
    let title = if restart.is_some() {
        format!("Void {} instalada", rel.version)
    } else {
        format!("Void {} disponible", rel.version)
    };
    let sub = if restart.is_some() {
        if can_restart {
            "Reinicia para usar la versión nueva.".to_string()
        } else {
            "Cierra y vuelve a abrir Void para terminar.".to_string()
        }
    } else if started {
        "Cuando termine, cierra y vuelve a abrir Void".to_string()
    } else {
        format!("Tienes la versión {CURRENT}")
    };
    let inner_w = width - PAD * 2.0;
    let labels: Vec<(&str, bool, &str, Click)> = if restart.is_some() {
        if can_restart {
            vec![("Reiniciar ahora", true, "restart", Click::Restart), ("Más tarde", false, "later", Click::Dismiss)]
        } else {
            vec![("Cerrar", false, "later", Click::Dismiss)]
        }
    } else if started {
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
            // Mismo panel que el resto de los flotantes: superficie, borde y radio 8.
            widgets::float_panel(ui.painter(), &th, outer);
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
        Some(Click::Restart) => app.restart_now(ctx),
        Some(Click::Update) => app.start_update(ctx),
        Some(Click::Notes) => open_url(&rel.url),
        Some(Click::Dismiss) => app.updates.dismiss(),
        None => {}
    }
}

// ------------------------------------------------ popup de la campanita

/// Rebote del punto de la campanita: dos saltos (el segundo más bajo) cada
/// `BOUNCE_EVERY` segundos. Devuelve la altura en px y cuándo repintar.
const BOUNCE_EVERY: f64 = 4.0;
const BOUNCE_HOPS: [(f64, f64, f32); 2] = [(0.0, 0.45, 4.0), (0.45, 0.75, 1.5)];

pub fn bell_bounce(t: f64) -> (f32, Duration) {
    let phase = t.rem_euclid(BOUNCE_EVERY);
    for (start, end, height) in BOUNCE_HOPS {
        if (start..end).contains(&phase) {
            let s = (phase - start) / (end - start);
            return (height * (std::f64::consts::PI * s).sin() as f32, Duration::ZERO);
        }
    }
    (0.0, Duration::from_secs_f64(BOUNCE_EVERY - phase))
}

/// «Última revisión: hace N min/h/d», o «Aún no se ha revisado». Función pura.
pub fn last_check_text(now: i64, last: i64) -> String {
    if last <= 0 {
        return "Aún no se ha revisado".into();
    }
    let mins = ((now - last).max(0)) / 60;
    let ago = if mins < 1 {
        "menos de 1 min".to_string()
    } else if mins < 60 {
        format!("{mins} min")
    } else if mins < 60 * 24 {
        format!("{} h", mins / 60)
    } else {
        format!("{} d", mins / (60 * 24))
    };
    format!("Última revisión: hace {ago}")
}

enum BellClick {
    Restart,
    Update,
    Notes,
    Check,
    Privacy,
}

/// Popup anclado bajo la campanita de la barra superior.
pub fn bell_popup(app: &mut App, ctx: &egui::Context) {
    if !app.bell_open {
        return;
    }
    let Some(anchor) = app.bell_anchor else { return };
    app.updates.notice_seen = app.updates.notice_key();
    let th = app.theme.clone();
    const W: f32 = 300.0;
    const PAD: f32 = 16.0;
    const BTN_H: f32 = 26.0;
    const GAP: f32 = 8.0;
    let inner_w = W - PAD * 2.0;
    let title_font = app.ui_bold(0.0);
    let sub_font = app.ui_font(-1.0);
    let pending = app.updates.pending().cloned();
    let restart = app.updates.restart_pending.clone();
    let can_restart = app.updates.can_restart();
    let started = app.updates.update_started;
    let checking = app.updates.checking();
    let enabled = app.settings.check_updates;

    // Filas de texto: (galley, espacio previo).
    let mut texts: Vec<(std::sync::Arc<egui::Galley>, f32)> = Vec::new();
    // Botones: (etiqueta, primario, id, acción).
    let mut buttons: Vec<(String, bool, &str, BellClick)> = Vec::new();
    let mut link: Option<(std::sync::Arc<egui::Galley>, BellClick)> = None;
    ctx.fonts_mut(|f| {
        let mut add = |t: &str, font: &egui::FontId, c: Color32, gap: f32| {
            texts.push((f.layout(t.to_string(), font.clone(), c, inner_w), gap));
        };
        if let Some(v) = &restart {
            add(&format!("Void {v} instalada"), &title_font, th.foreground, 0.0);
            if can_restart {
                add("Reinicia para usar la versión nueva.", &sub_font, th.muted(), 4.0);
                buttons.push(("Reiniciar ahora".into(), true, "bell_restart", BellClick::Restart));
            } else {
                add("Cierra y vuelve a abrir Void para terminar.", &sub_font, th.muted(), 4.0);
            }
        } else if let Some(rel) = &pending {
            add(&format!("Void {} disponible", rel.version), &title_font, th.foreground, 0.0);
            if started {
                add("Cuando termine, cierra y vuelve a abrir Void", &sub_font, th.muted(), 4.0);
            } else {
                add(&format!("Tienes la versión {CURRENT}"), &sub_font, th.muted(), 4.0);
            }
            if !started {
                buttons.push(("Actualizar".into(), true, "bell_go", BellClick::Update));
            }
            buttons.push(("Ver novedades".into(), false, "bell_notes", BellClick::Notes));
        } else if !enabled {
            add("Buscar actualizaciones está desactivado", &title_font, th.foreground, 0.0);
            add(&format!("Void {CURRENT}"), &sub_font, th.muted(), 4.0);
            link = Some((
                f.layout_no_wrap("Activar en Configuración".into(), sub_font.clone(), th.accent),
                BellClick::Privacy,
            ));
        } else {
            add("Estás al día", &title_font, th.foreground, 0.0);
            add(&format!("Void {CURRENT}"), &sub_font, th.muted(), 4.0);
            let last = last_check_text(now_secs(), app.updates.last_check());
            add(&last, &sub_font, th.muted(), 2.0);
            if app.updates.failed && !checking {
                add("No se pudo revisar", &sub_font, th.muted(), 2.0);
            }
            let label = if checking { "Buscando…" } else { "Buscar ahora" };
            buttons.push((label.into(), false, "bell_check", BellClick::Check));
        }
    });
    let widths: Vec<f32> = ctx.fonts_mut(|f| {
        buttons
            .iter()
            .map(|(l, ..)| f.layout_no_wrap(l.clone(), sub_font.clone(), th.foreground).size().x + 20.0)
            .collect()
    });

    let text_h: f32 = texts.iter().map(|(g, gap)| g.size().y + gap).sum();
    let tail_h = if !buttons.is_empty() {
        12.0 + BTN_H
    } else if let Some((g, _)) = &link {
        12.0 + g.size().y
    } else {
        0.0
    };
    let height = PAD * 2.0 + text_h + tail_h;
    let screen = ctx.content_rect();
    let left = (anchor.right() - W).max(screen.left() + 8.0);
    let pos = Pos2::new(left, anchor.bottom() + 4.0);
    let mut click = None;
    let area = egui::Area::new(Id::new("bell_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(W, height), Sense::hover());
            // Mismo panel que el resto de los flotantes: superficie, borde y radio 8.
            widgets::float_panel(ui.painter(), &th, outer);
            let x = outer.left() + PAD;
            let mut y = outer.top() + PAD;
            for (g, gap) in &texts {
                y += gap;
                ui.painter().galley(Pos2::new(x, y), g.clone(), th.foreground);
                y += g.size().y;
            }
            y += 12.0;
            let mut cx = x;
            for (i, (label, primary, id, action)) in buttons.into_iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(cx, y), vec2(widths[i], BTN_H));
                let busy = matches!(action, BellClick::Check) && checking;
                if pill(ui, app, r, &label, primary, id) && !busy {
                    click = Some(action);
                }
                cx = r.right() + GAP;
            }
            if let Some((g, action)) = link {
                let r = Rect::from_min_size(Pos2::new(x, y), g.size());
                let resp = ui
                    .interact(r, Id::new("bell_link"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().galley(r.min, g, th.accent);
                if resp.hovered() {
                    ui.painter().hline(r.x_range(), r.bottom() - 1.0, Stroke::new(1.0, th.accent));
                }
                if resp.clicked() {
                    click = Some(action);
                }
            }
        });
    match click {
        Some(BellClick::Restart) => app.restart_now(ctx),
        Some(BellClick::Update) => {
            app.start_update(ctx);
        }
        Some(BellClick::Notes) => {
            if let Some(rel) = &pending {
                open_url(&rel.url);
            }
        }
        Some(BellClick::Check) => app.updates.check_now(ctx),
        Some(BellClick::Privacy) => {
            app.bell_open = false;
            app.open_settings(crate::app::SettingsPage::Privacy);
        }
        None => {}
    }
    // Clic fuera (ni en el popup ni en la campanita) lo cierra.
    let outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p))
    });
    if outside {
        app.bell_open = false;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn el_flotante_sale_solo_si_el_aviso_llego_con_foco() {
        use super::toast_decision;
        // Llega con la ventana activa: sale, y sigue saliendo aunque se pierda el foco.
        let d = toast_decision(None, "disponible 0.3.0", true);
        assert_eq!(d, ("disponible 0.3.0".to_string(), true));
        assert_eq!(toast_decision(Some(&d), "disponible 0.3.0", false).1, true);
        // Llega sin foco: queda solo en la campanita, aunque luego vuelva el foco.
        let d = toast_decision(None, "disponible 0.3.0", false);
        assert_eq!(toast_decision(Some(&d), "disponible 0.3.0", true).1, false);
        // Un aviso nuevo (ya instalada) se decide de nuevo.
        assert_eq!(toast_decision(Some(&d), "instalada 0.3.0", true).1, true);
    }

    #[test]
    fn el_punto_rebota_y_descansa() {
        use super::bell_bounce;
        use std::time::Duration;
        let (h, next) = bell_bounce(0.225);
        assert!((h - 4.0).abs() < 1e-3 && next == Duration::ZERO);
        let (h2, _) = bell_bounce(0.6);
        assert!(h2 > 0.0 && h2 <= 1.5);
        let (rest, next) = bell_bounce(2.0);
        assert_eq!(rest, 0.0);
        assert!((next.as_secs_f64() - 2.0).abs() < 1e-6);
        // Periódico.
        assert_eq!(bell_bounce(4.225).0, bell_bounce(0.225).0);
    }

    use super::*;

    #[test]
    fn disk_poll_interval_depends_on_watching_and_bundle() {
        assert_eq!(disk_poll_interval(true, true), Some(DISK_POLL));
        assert_eq!(disk_poll_interval(false, true), Some(IDLE_DISK_POLL));
        assert_eq!(disk_poll_interval(false, false), None);
    }

    #[test]
    fn texto_de_hace_n() {
        assert_eq!(last_check_text(1000, 0), "Aún no se ha revisado");
        assert_eq!(last_check_text(1030, 1000), "Última revisión: hace menos de 1 min");
        assert_eq!(last_check_text(1000 + 5 * 60, 1000), "Última revisión: hace 5 min");
        assert_eq!(last_check_text(1000 + 3 * 3600 + 10, 1000), "Última revisión: hace 3 h");
        assert_eq!(last_check_text(1000 + 2 * 86400, 1000), "Última revisión: hace 2 d");
        assert_eq!(last_check_text(500, 1000), "Última revisión: hace menos de 1 min");
    }

    #[test]
    fn version_del_plist() {
        let p = "<dict>\n<key>CFBundleShortVersion</key><string>x</string>\n<key>CFBundleShortVersionString</key>\n\t<string> 0.1.5 </string>\n</dict>";
        assert_eq!(plist_version(p), Some("0.1.5".into()));
        assert_eq!(plist_version("<key>CFBundleVersion</key><string>1</string>"), None);
        assert_eq!(plist_version("<key>CFBundleShortVersionString</key><string>abc</string>"), None);
        assert_eq!(plist_version(""), None);
    }

    #[test]
    fn decide_reinicio() {
        assert_eq!(restart_decision(Some("0.1.5"), "0.1.4"), Some("0.1.5".into()));
        assert_eq!(restart_decision(Some("0.1.4"), "0.1.4"), None);
        assert_eq!(restart_decision(Some("0.1.3"), "0.1.4"), None);
        assert_eq!(restart_decision(None, "0.1.4"), None);
    }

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
        assert_eq!(method_from("/Applications/Void.app/x", true), Method::Homebrew);
        assert_eq!(method_from("/Applications/Void.app/x", false), Method::Manual);
        assert_eq!(method_from("/Applications/Promsole.app/x", true), Method::Homebrew);
        assert_eq!(
            method_from(r"C:\Users\a\scoop\apps\void-rift\current\void-rift.exe", false),
            Method::Scoop
        );
        assert_eq!(
            method_from(r"C:\Users\a\scoop\apps\promsole\current\promsole.exe", false),
            Method::ScoopLegacy
        );
        assert_eq!(Method::Scoop.command(), Some("scoop update void-rift"));
        assert_eq!(Method::ScoopLegacy.command(), Some("scoop update promsole"));
        assert_eq!(
            method_from("/usr/lib/node_modules/void-rift/vendor/void-rift", false),
            Method::Npm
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

    #[test]
    fn version_del_redirect() {
        let u = "https://github.com/roydev-dw/void-rift-releases/releases/tag/v0.1.15";
        assert_eq!(parse_latest_redirect(u), Some("0.1.15".into()));
        // La `v` es opcional; se aceptan barras finales y espacios.
        assert_eq!(
            parse_latest_redirect("https://github.com/o/r/releases/tag/0.1.15/"),
            Some("0.1.15".into())
        );
        assert_eq!(
            parse_latest_redirect(" https://github.com/o/r/releases/tag/V1.2 "),
            Some("1.2".into())
        );
        // El prerelease se conserva en el texto (lo ignora `parse_version`).
        assert_eq!(
            parse_latest_redirect("https://github.com/o/r/releases/tag/v0.2.0-beta.1"),
            Some("0.2.0-beta.1".into())
        );
        // También valen rutas relativas, por si el Location no es absoluto.
        assert_eq!(
            parse_latest_redirect("/roydev-dw/void-rift-releases/releases/tag/v0.1.15"),
            Some("0.1.15".into())
        );
        assert_eq!(parse_latest_redirect("https://github.com/o/r/releases"), None);
        assert_eq!(parse_latest_redirect("https://github.com/o/r/releases/tag/"), None);
        assert_eq!(parse_latest_redirect("https://github.com/o/r/releases/tag/vbasura"), None);
        assert_eq!(parse_latest_redirect("https://github.com/o/r/releases/tag/v0.1/x"), None);
        assert_eq!(parse_latest_redirect(""), None);
    }

    #[test]
    fn notas_del_changelog() {
        let md = "# Novedades\n\n## 0.1.15\n\n- Uno\n\n- Dos\n\nDetalle\n\n## 0.1.14\n\n- Viejo\n";
        assert_eq!(changelog_notes(md, "0.1.15"), "- Uno\n- Dos\nDetalle");
        assert_eq!(changelog_notes(md, "0.1.14"), "- Viejo");
        assert_eq!(changelog_notes(md, "0.1.99"), "");
        // El encabezado puede llevar `v`, y la versión buscada también.
        let md2 = "## v0.1.15\n- Uno\n## 0.1.14\n- Viejo";
        assert_eq!(changelog_notes(md2, "0.1.15"), "- Uno");
        assert_eq!(changelog_notes(md2, "v0.1.15"), "- Uno");
        // Como máximo 6 líneas, unidas con `\n`.
        let md3 = format!("## 0.1.15\n{}", (1..=8).map(|i| format!("- L{i}\n")).collect::<String>());
        let notes = changelog_notes(&md3, "0.1.15");
        assert_eq!(notes.lines().count(), 6);
        assert!(notes.starts_with("- L1") && notes.ends_with("- L6"));
        // Un `### sub` no cierra la sección (solo cierra `## `).
        assert_eq!(changelog_notes("## 0.1.15\n- Uno\n### Detalle\n- Dos", "0.1.15"), "- Uno\n### Detalle\n- Dos");
    }

    /// Consulta real a GitHub por el endpoint web (sin la API):
    /// `cargo test fetch_latest_real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fetch_latest_real() {
        let r = fetch_latest().expect("consulta");
        println!("última versión: {} — {}", r.version, r.url);
        println!("novedades:\n{}", r.notes);
        assert!(parse_version(&r.version).is_some());
    }
}
