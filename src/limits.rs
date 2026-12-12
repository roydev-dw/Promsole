//! Límites del plan de Claude en la statusline: lee la sesión de Claude Code
//! (Keychain en macOS, `~/.claude/.credentials.json` en el resto) y consulta el
//! mismo endpoint que `/usage`. Nunca renueva el token ni escribe credenciales:
//! si venció, conserva los últimos valores (desactualizados) hasta que Claude
//! Code lo renueve por su cuenta. El token no se registra ni se guarda.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local};
use egui::Color32;
use serde::Deserialize;

use crate::theme::Theme;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const FIRST_FETCH_DELAY: Duration = Duration::from_secs(3);
const FETCH_EVERY: Duration = Duration::from_secs(300);
/// Desde este porcentaje la barra pasa al color de error.
pub const CRITICAL_PCT: f32 = 80.0;
const WEEKDAYS: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

/// Una ventana de uso: porcentaje (0-100) y reinicio (segundos desde la época).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub pct: f32,
    pub resets_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub opus: Option<Window>,
    pub sonnet: Option<Window>,
}

#[derive(Deserialize)]
struct RawWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

#[derive(Deserialize)]
struct RawUsage {
    five_hour: Option<RawWindow>,
    seven_day: Option<RawWindow>,
    seven_day_opus: Option<RawWindow>,
    seven_day_sonnet: Option<RawWindow>,
}

fn window(raw: Option<RawWindow>) -> Option<Window> {
    let raw = raw?;
    Some(Window {
        pct: raw.utilization?.clamp(0.0, 100.0) as f32,
        resets_at: raw
            .resets_at
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
            .map(|t| t.timestamp()),
    })
}

/// Interpreta la respuesta de `/api/oauth/usage`; `None` si no es JSON válido.
pub fn parse_usage(json: &str) -> Option<Usage> {
    let raw: RawUsage = serde_json::from_str(json).ok()?;
    Some(Usage {
        five_hour: window(raw.five_hour),
        seven_day: window(raw.seven_day),
        opus: window(raw.seven_day_opus),
        sonnet: window(raw.seven_day_sonnet),
    })
}

/// Credenciales de Claude Code: token de acceso y vencimiento (ms desde la época).
pub struct Creds {
    token: String,
    expires_at_ms: Option<i64>,
}

impl Creds {
    pub fn expired(&self, now_ms: i64) -> bool {
        self.expires_at_ms.is_some_and(|e| e <= now_ms)
    }
}

pub fn parse_credentials(json: &str) -> Option<Creds> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let o = v.get("claudeAiOauth")?;
    let token = o.get("accessToken")?.as_str()?.to_string();
    if token.is_empty() {
        return None;
    }
    Some(Creds { token, expires_at_ms: o.get("expiresAt").and_then(|e| e.as_i64()) })
}

fn read_credentials() -> Option<Creds> {
    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", "Claude Code-credentials", "-w"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if let Some(c) = parse_credentials(&String::from_utf8_lossy(&out.stdout)) {
            return Some(c);
        }
    }
    let path = dirs::home_dir()?.join(".claude").join(".credentials.json");
    parse_credentials(&std::fs::read_to_string(path).ok()?)
}

enum FetchError {
    /// Sin credenciales o token vencido: se espera a que Claude Code lo renueve.
    Unavailable,
    Http,
}

fn fetch() -> Result<Usage, FetchError> {
    let creds = read_credentials().ok_or(FetchError::Unavailable)?;
    if creds.expired(chrono::Utc::now().timestamp_millis()) {
        return Err(FetchError::Unavailable);
    }
    let auth = format!("Authorization: Bearer {}", creds.token);
    let body = crate::updates::curl(&[
        "-fsS",
        "--max-time",
        "15",
        "-H",
        &auth,
        "-H",
        "anthropic-beta: oauth-2025-04-20",
        "-H",
        "Accept: application/json",
        "-H",
        "User-Agent: claude-code/2.1.0",
        USAGE_URL,
    ])
    .map_err(|_| FetchError::Http)?;
    parse_usage(&body).ok_or(FetchError::Http)
}

// ------------------------------------------------------------ formato

/// `HH:MM`, con el día abreviado delante si `with_day` y no es hoy.
pub fn reset_label(reset: DateTime<Local>, now: DateTime<Local>, with_day: bool) -> String {
    let hm = reset.format("%H:%M");
    if with_day && reset.date_naive() != now.date_naive() {
        let day = WEEKDAYS[reset.weekday().num_days_from_monday() as usize];
        format!("{day} {hm}")
    } else {
        hm.to_string()
    }
}

fn local(secs: i64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp(secs, 0).map(|t| t.with_timezone(&Local))
}

/// `en 2 h 49 min` / `en 12 min`.
fn remaining(secs: i64) -> String {
    let mins = secs.max(0) / 60;
    if mins >= 60 {
        format!("en {} h {} min", mins / 60, mins % 60)
    } else {
        format!("en {mins} min")
    }
}

/// Color de relleno de la barra: acento, o error desde `CRITICAL_PCT`.
pub fn bar_color(th: &Theme, pct: f32) -> Color32 {
    if pct >= CRITICAL_PCT { th.error() } else { th.accent }
}

pub fn pct_text(w: &Window) -> String {
    format!("{}%", w.pct.round() as i32)
}

/// Texto `↺ HH:MM` de una ventana (vacío si no trae reinicio).
pub fn reset_text(w: &Window, now: DateTime<Local>, with_day: bool) -> String {
    w.resets_at
        .and_then(local)
        .map(|t| format!("↺ {}", reset_label(t, now, with_day)))
        .unwrap_or_default()
}

fn tip_line(name: &str, w: &Window, now: DateTime<Local>) -> String {
    let mut s = format!("{name}: {} % usado", w.pct.round() as i32);
    if let Some(t) = w.resets_at.and_then(local) {
        // Las ventanas semanales llevan el día; la de 5 horas sólo la hora.
        let with_day = !name.starts_with("Sesión");
        s += &format!(
            " · se reinicia {} ({})",
            reset_label(t, now, with_day),
            remaining(t.timestamp() - now.timestamp())
        );
    }
    s
}

/// Tooltip: una línea por ventana y cuándo se actualizó.
pub fn tooltip(u: &Usage, stale: bool, age: Duration, now: DateTime<Local>) -> String {
    let mut lines = Vec::new();
    for (name, w) in [
        ("Sesión (5 horas)", u.five_hour),
        ("Semana", u.seven_day),
        ("Opus (semana)", u.opus),
        ("Sonnet (semana)", u.sonnet),
    ] {
        if let Some(w) = w {
            lines.push(tip_line(name, &w, now));
        }
    }
    lines.push(format!(
        "Actualizado hace {} min{}",
        age.as_secs() / 60,
        if stale { " (desactualizado)" } else { "" }
    ));
    lines.join("\n")
}

// ------------------------------------------------------------ estado

pub struct State {
    pub usage: Option<Usage>,
    pub fetched_at: Option<Instant>,
    /// La última consulta falló: se muestran los valores anteriores.
    pub stale: bool,
    /// `--fake-limits`: datos de muestra, sin red ni credenciales.
    fake: bool,
    delay: Duration,
    started: Instant,
    last_try: Option<Instant>,
    rx: Option<Receiver<Result<Usage, FetchError>>>,
}

impl State {
    /// `immediate`: en capturas de pantalla se consulta sin esperar.
    pub fn new(immediate: bool) -> Self {
        Self {
            usage: None,
            fetched_at: None,
            stale: false,
            fake: false,
            delay: if immediate { Duration::ZERO } else { FIRST_FETCH_DELAY },
            started: Instant::now(),
            last_try: None,
            rx: None,
        }
    }

    pub fn set_fake(&mut self) {
        let in_secs = |s: i64| Some(chrono::Utc::now().timestamp() + s);
        let w = |pct, s| Some(Window { pct, resets_at: in_secs(s) });
        self.usage = Some(Usage {
            five_hour: w(16.0, 2 * 3600 + 49 * 60),
            seven_day: w(62.0, 21 * 3600 + 9 * 60),
            opus: None,
            sonnet: w(41.0, 21 * 3600 + 9 * 60),
        });
        self.fetched_at = Some(Instant::now());
        self.fake = true;
    }

    /// Se llama en cada cuadro: recoge el resultado y lanza la consulta periódica.
    pub fn tick(&mut self, ctx: &egui::Context, enabled: bool) {
        if let Some(rx) = &self.rx {
            let got = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Disconnected) => Some(Err(FetchError::Http)),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(r) = got {
                self.rx = None;
                match r {
                    Ok(u) => {
                        self.usage = Some(u);
                        self.fetched_at = Some(Instant::now());
                        self.stale = false;
                    }
                    Err(_) => self.stale = true,
                }
            }
        }
        if !enabled || self.fake || self.rx.is_some() {
            return;
        }
        let due = match self.last_try {
            None => self.started.elapsed() >= self.delay,
            Some(t) => t.elapsed() >= FETCH_EVERY,
        };
        if due {
            self.last_try = Some(Instant::now());
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(fetch());
                ctx.request_repaint();
            });
            self.rx = Some(rx);
        }
        // Despierta aunque la app esté quieta (el tooltip y la hora cambian).
        ctx.request_repaint_after(Duration::from_secs(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn parsea_uso_con_nulos() {
        let j = r#"{"five_hour":{"utilization":16.4,"resets_at":"2026-12-12T17:40:00.46+00:00"},
            "seven_day":{"utilization":62.0,"resets_at":null},
            "seven_day_opus":null,"seven_day_sonnet":{"utilization":null,"resets_at":null},"extra":1}"#;
        let u = parse_usage(j).unwrap();
        let f = u.five_hour.unwrap();
        assert_eq!(pct_text(&f), "16%");
        assert_eq!(f.resets_at, Some(1_797_097_200));
        assert_eq!(u.seven_day.unwrap().resets_at, None);
        assert!(u.opus.is_none() && u.sonnet.is_none());
        assert!(parse_usage("no es json").is_none());
        assert_eq!(parse_usage("{}").unwrap(), Usage::default());
    }

    #[test]
    fn parsea_credenciales_vigentes_y_vencidas() {
        let j = r#"{"claudeAiOauth":{"accessToken":"abc","refreshToken":"r","expiresAt":2000}}"#;
        let c = parse_credentials(j).unwrap();
        assert!(!c.expired(1999));
        assert!(c.expired(2000));
        let sin = parse_credentials(r#"{"claudeAiOauth":{"accessToken":"abc"}}"#).unwrap();
        assert!(!sin.expired(i64::MAX));
        assert!(parse_credentials(r#"{"claudeAiOauth":{"accessToken":""}}"#).is_none());
        assert!(parse_credentials(r#"{"otro":1}"#).is_none());
    }

    #[test]
    fn prefijo_de_dia_solo_si_no_es_hoy() {
        let now = Local.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap(); // sábado
        let hoy = Local.with_ymd_and_hms(2026, 12, 12, 18, 5, 0).unwrap();
        let dom = Local.with_ymd_and_hms(2026, 12, 13, 8, 59, 0).unwrap();
        assert_eq!(reset_label(hoy, now, true), "18:05");
        assert_eq!(reset_label(dom, now, true), "dom 08:59");
        assert_eq!(reset_label(dom, now, false), "08:59");
        let mie = Local.with_ymd_and_hms(2026, 12, 16, 7, 0, 0).unwrap();
        assert_eq!(reset_label(mie, now, true), "mié 07:00");
    }

    #[test]
    fn color_de_barra_rojo_desde_80() {
        let th = crate::theme::by_name("Voidwalker");
        assert_eq!(bar_color(&th, 79.4), th.accent);
        assert_eq!(bar_color(&th, 80.0), th.error());
        assert_eq!(bar_color(&th, 100.0), th.error());
    }

    #[test]
    fn tooltip_lista_ventanas_y_antiguedad() {
        let now = Local.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap();
        let at = |h, m| Some(Local.with_ymd_and_hms(2026, 12, 13, h, m, 0).unwrap().timestamp());
        let u = Usage {
            five_hour: Some(Window { pct: 16.0, resets_at: Some(now.timestamp() + 2 * 3600 + 49 * 60) }),
            seven_day: Some(Window { pct: 62.0, resets_at: at(8, 59) }),
            opus: None,
            sonnet: Some(Window { pct: 5.0, resets_at: None }),
        };
        let t = tooltip(&u, true, Duration::from_secs(190), now);
        let l: Vec<&str> = t.lines().collect();
        assert_eq!(l[0], "Sesión (5 horas): 16 % usado · se reinicia 14:49 (en 2 h 49 min)");
        assert_eq!(l[1], "Semana: 62 % usado · se reinicia dom 08:59 (en 20 h 59 min)");
        assert_eq!(l[2], "Sonnet (semana): 5 % usado");
        assert_eq!(l[3], "Actualizado hace 3 min (desactualizado)");
    }
}
