//! Lógica pura de los workspaces como conjunto de servicios: qué pestañas
//! levantar o detener, el resumen de estado de la tarjeta, la URL local del
//! servidor, el puerto ocupado y el aviso «Claude te necesita». Nada de aquí
//! toca egui, el disco ni el shell, para poder probarlo a fondo.

use crate::links::{LinkTarget, find_links};
use std::collections::HashSet;

// ------------------------------------------------- levantar / detener todo

/// Lo que importa de una pestaña para levantarla o detenerla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabState {
    /// Tiene un comando con el que levantarla (guardado o el de antes de cerrar).
    pub has_start: bool,
    /// Su shell está vivo y listo para recibir un comando (sin cola pendiente).
    pub ready: bool,
    /// Hay un comando en curso.
    pub running: bool,
    /// No corre y el último bloque terminado salió con código != 0.
    pub failed: bool,
}

/// ¿Cuenta como fallo para el resumen? Ctrl+C (130) y SIGTERM (143) son
/// detenciones del usuario, no fallos del servicio.
pub fn is_failure(exit_code: i32) -> bool {
    !matches!(exit_code, 0 | 130 | 143)
}

/// Último bloque de un panel: (comando, código de salida, ¿tiene hora de fin?).
pub type LastBlock<'a> = (&'a str, Option<i32>, bool);

/// ¿Se cortó el bloque antes de acabar? Sin código ni fin (corría al cerrar la
/// app) o terminado por Ctrl+C (130) / SIGTERM (143). Cualquier otro código,
/// incluido 0, es un comando que terminó solo y no se relanza.
fn cut_short(b: &LastBlock) -> bool {
    matches!((b.1, b.2), (None, false) | (Some(130 | 143), _))
}

/// Comando con el que se levanta una pestaña, por orden: su comando de inicio
/// guardado; el que se estaba ejecutando al cerrar la app (`interrupted`, el
/// aviso de reanudación del panel); el del último bloque del panel si quedó
/// cortado (`last`). `claude` queda fuera de los respaldos: su reanudación
/// tiene su propio ajuste y este botón no debe lanzarlo solo.
pub fn effective_start_command(start: Option<&str>, interrupted: Option<&str>, last: Option<LastBlock>) -> Option<String> {
    let clean = |c: &str| Some(c.trim()).filter(|c| !c.is_empty()).map(str::to_string);
    let not_claude = |c: &String| c.split_whitespace().next().and_then(|w| w.rsplit('/').next()) != Some("claude");
    if let Some(c) = start.and_then(clean) {
        return Some(c);
    }
    interrupted
        .and_then(clean)
        .filter(not_claude)
        .or_else(|| last.filter(cut_short).and_then(|b| clean(b.0)).filter(not_claude))
}

/// Pestañas a las que «Levantar todo» les manda su comando de inicio.
pub fn tabs_to_start(tabs: &[(u64, TabState)]) -> Vec<u64> {
    tabs.iter().filter(|(_, s)| s.has_start && s.ready && !s.running).map(|(id, _)| *id).collect()
}

/// Pestañas a las que «Detener todo» les manda Ctrl+C.
pub fn tabs_to_stop(tabs: &[(u64, TabState)]) -> Vec<u64> {
    tabs.iter().filter(|(_, s)| s.running).map(|(id, _)| *id).collect()
}

/// Partes del resumen de la tarjeta de workspace, con `true` si va en color de
/// error: «3/4 corriendo · 1 falló». Las partes que valen 0 se omiten.
pub fn summary_parts(running: usize, total: usize, failed: usize) -> Vec<(String, bool)> {
    let mut parts = Vec::new();
    if running > 0 {
        parts.push((format!("{running}/{total} corriendo"), false));
    }
    match failed {
        0 => {}
        1 => parts.push(("1 falló".to_string(), true)),
        n => parts.push((format!("{n} fallaron"), true)),
    }
    parts
}

/// Resumen de un workspace a partir del estado de cada pestaña.
pub fn summary_of(tabs: &[(u64, TabState)]) -> Vec<(String, bool)> {
    let running = tabs.iter().filter(|(_, s)| s.running).count();
    let failed = tabs.iter().filter(|(_, s)| s.failed).count();
    summary_parts(running, tabs.len(), failed)
}

/// Qué muestra la segunda línea de la tarjeta (la caja del último comando).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusLine {
    /// «Claude te necesita», en ámbar.
    Needs,
    /// Resumen de servicios del workspace.
    Services,
    /// Último comando (sólo en la tarjeta activa).
    LastCommand,
}

pub fn status_line(needs: bool, has_summary: bool, active: bool, has_cmd: bool) -> Option<StatusLine> {
    if needs {
        Some(StatusLine::Needs)
    } else if has_summary {
        Some(StatusLine::Services)
    } else if active && has_cmd {
        Some(StatusLine::LastCommand)
    } else {
        None
    }
}

// ------------------------------------------------------ «Claude te necesita»

/// Pestañas que pasaron a «necesita al usuario» desde el cuadro anterior.
pub fn new_needs(prev: &HashSet<u64>, now: &HashSet<u64>) -> Vec<u64> {
    let mut v: Vec<u64> = now.difference(prev).copied().collect();
    v.sort_unstable();
    v
}

/// Misma regla que el resto de avisos: sólo si la ventana no tiene el foco o
/// la pestaña no es la que se está viendo.
pub fn should_notify_needs(enabled: bool, window_focused: bool, tab_active: bool) -> bool {
    enabled && !(window_focused && tab_active)
}

// ------------------------------------------------------ servidor y puerto

/// URL local de un servidor de desarrollo detectada en la salida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerUrl {
    pub port: u16,
    /// URL a abrir (`0.0.0.0` se abre como `localhost`).
    pub url: String,
}

impl ServerUrl {
    pub fn label(&self) -> String {
        format!("localhost:{}", self.port)
    }
}

/// Convierte una URL en `ServerUrl` si apunta a esta máquina con puerto.
fn parse_local_url(url: &str) -> Option<ServerUrl> {
    let (scheme, rest) = if let Some(r) = url.strip_prefix("http://") {
        ("http", r)
    } else {
        ("https", url.strip_prefix("https://")?)
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']')?;
        (&authority[..=close], authority[close + 1..].strip_prefix(':')?)
    } else {
        authority.split_once(':')?
    };
    let host = match host {
        "localhost" | "127.0.0.1" | "[::1]" => host,
        "0.0.0.0" => "localhost",
        _ => return None,
    };
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    Some(ServerUrl { port, url: format!("{scheme}://{host}:{port}{tail}") })
}

/// Última URL local de la línea, si la hay.
pub fn find_server_url(line: &str) -> Option<ServerUrl> {
    find_links(line)
        .into_iter()
        .filter_map(|(_, t)| match t {
            LinkTarget::Url(u) => parse_local_url(&u),
            _ => None,
        })
        .last()
}

fn parse_port(digits: &str) -> Option<u16> {
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    digits.parse().ok().filter(|p| *p != 0)
}

/// Dígitos que empiezan en `from` (en bytes; el texto ya está en minúsculas).
fn digits_at(s: &str, from: usize) -> &str {
    let rest = &s[from..];
    &rest[..rest.bytes().take_while(u8::is_ascii_digit).count()]
}

/// Puerto de un mensaje de «ya en uso» (`line` en minúsculas).
fn extract_port(line: &str) -> Option<u16> {
    // 1. «port 3000», «port: 3000», «on port 3000», «port 3000 is already…».
    let b = line.as_bytes();
    for (i, _) in line.match_indices("port") {
        let before_ok = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        if !before_ok {
            continue;
        }
        let mut j = i + 4;
        while j < b.len() && matches!(b[j], b' ' | b':' | b'"' | b'\'') {
            j += 1;
        }
        if let Some(p) = parse_port(digits_at(line, j)) {
            return Some(p);
        }
    }
    // 2. Después de «in use»: `:::3000`, `127.0.0.1:8080`, `[::]:80`.
    if let Some(at) = line.rfind("in use") {
        let tail = &line[at..];
        if let Some(c) = tail.rfind(':') {
            if let Some(p) = parse_port(digits_at(tail, c + 1)) {
                return Some(p);
            }
        }
    }
    // 3. Antes: Go (`listen tcp :8080: bind: …`) y Python (`('127.0.0.1', 8000)`).
    for (i, _) in line.match_indices(':') {
        let d = digits_at(line, i + 1);
        if !d.is_empty() && line[i + 1 + d.len()..].starts_with(':') {
            if let Some(p) = parse_port(d) {
                return Some(p);
            }
        }
    }
    for (i, _) in line.match_indices(", ") {
        let d = digits_at(line, i + 2);
        if !d.is_empty() && line[i + 2 + d.len()..].starts_with(')') {
            if let Some(p) = parse_port(d) {
                return Some(p);
            }
        }
    }
    None
}

/// `Some(puerto)` si la línea es un error de puerto ocupado (`Some(None)` si
/// no se pudo leer el puerto). «Port 5173 is in use, trying another one» de
/// Vite NO cuenta: el servidor sigue con otro puerto.
pub fn find_port_busy(line: &str) -> Option<Option<u16>> {
    let l = line.to_lowercase();
    let busy = l.contains("eaddrinuse")
        || l.contains("address already in use")
        || (l.contains("port") && l.contains("already in use"))
        || l.contains("already running on port");
    busy.then(|| extract_port(&l))
}

/// Qué se sabe del servidor de un panel mientras corre su comando.
#[derive(Clone, Debug, Default)]
pub struct ServerInfo {
    pub url: Option<ServerUrl>,
    /// Puerto ocupado detectado. Sobrevive al fin del comando (el servidor
    /// suele morir al instante) y se borra al lanzar el siguiente.
    pub busy: Option<Option<u16>>,
    /// Primera línea (índice absoluto, contando las recortadas) por analizar.
    scanned: usize,
    version: Option<u64>,
}

impl ServerInfo {
    /// Analiza sólo las líneas nuevas del buffer. La última se vuelve a
    /// mirar la próxima vez porque puede estar incompleta.
    pub fn scan(&mut self, version: u64, dropped: usize, len: usize, line_at: impl Fn(usize) -> String) {
        if self.version == Some(version) {
            return;
        }
        self.version = Some(version);
        for i in self.scanned.max(dropped) - dropped..len {
            let text = line_at(i);
            if let Some(u) = find_server_url(&text) {
                self.url = Some(u);
                self.busy = None; // el servidor levantó (p. ej. en otro puerto)
            }
            if let Some(p) = find_port_busy(&text) {
                self.busy = Some(p);
            }
        }
        self.scanned = dropped + len.saturating_sub(1);
    }

    /// Terminó el comando: la URL ya no sirve; el puerto ocupado se queda.
    pub fn end_command(&mut self) {
        self.url = None;
        self.scanned = 0;
        self.version = None;
    }

    /// Empieza un comando nuevo.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Texto rojo de la tarjeta para un puerto ocupado.
pub fn busy_label(port: Option<u16>) -> String {
    match port {
        Some(p) => format!("Puerto {p} ocupado"),
        None => "Puerto ocupado".to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn comando_efectivo_prefiere_el_guardado() {
        let l = Some(("npm run x", None, false));
        assert_eq!(effective_start_command(Some("npm run dev"), Some("sleep 300"), l).as_deref(), Some("npm run dev"));
        assert_eq!(effective_start_command(Some("claude"), Some("sleep 300"), l).as_deref(), Some("claude"));
    }

    #[test]
    fn comando_efectivo_cae_al_interrumpido() {
        let l = Some(("npm run x", None, false));
        assert_eq!(effective_start_command(None, Some(" npm run start:dev "), l).as_deref(), Some("npm run start:dev"));
        assert_eq!(effective_start_command(Some("  "), Some("sleep 300"), None).as_deref(), Some("sleep 300"));
    }

    #[test]
    fn comando_efectivo_excluye_claude_del_respaldo() {
        assert_eq!(effective_start_command(None, Some("claude"), None), None);
        assert_eq!(effective_start_command(None, Some("/opt/homebrew/bin/claude --model opus"), None), None);
        assert_eq!(effective_start_command(None, Some("claudette run"), None).as_deref(), Some("claudette run"));
        assert_eq!(effective_start_command(None, None, Some(("claude --continue", None, false))), None);
        assert_eq!(effective_start_command(None, None, Some(("/usr/bin/claude", Some(130), true))), None);
    }

    #[test]
    fn comando_efectivo_sin_nada_no_levanta() {
        assert_eq!(effective_start_command(None, None, None), None);
        assert_eq!(effective_start_command(Some(""), Some("  "), Some(("  ", None, false))), None);
    }

    #[test]
    fn comando_efectivo_usa_el_ultimo_bloque_cortado() {
        let f = |b| effective_start_command(None, None, Some(b));
        // Corría al cerrar la app.
        assert_eq!(f((" npm run start:dev ", None, false)).as_deref(), Some("npm run start:dev"));
        // Detenido con Ctrl+C / SIGTERM.
        assert_eq!(f(("sleep 300", Some(130), true)).as_deref(), Some("sleep 300"));
        assert_eq!(f(("sleep 300", Some(143), true)).as_deref(), Some("sleep 300"));
    }

    #[test]
    fn comando_efectivo_ignora_el_ultimo_bloque_terminado() {
        let f = |b| effective_start_command(None, None, Some(b));
        assert_eq!(f(("git status", Some(0), true)), None);
        assert_eq!(f(("npm run build", Some(1), true)), None);
        // Un bloque anterior cortado no cuenta: `last` es sólo el último y éste acabó bien.
        assert_eq!(f(("ls", Some(0), true)), None);
    }

    use super::*;

    fn st(has_start: bool, ready: bool, running: bool, failed: bool) -> TabState {
        TabState { has_start, ready, running, failed }
    }

    #[test]
    fn levantar_solo_pestanas_listas_sin_comando_en_curso() {
        let tabs = [
            (1, st(true, true, false, false)),  // sí
            (2, st(true, true, true, false)),   // ya corre
            (3, st(false, true, false, false)), // sin comando de inicio
            (4, st(true, false, false, false)), // shell no listo
            (5, st(true, true, false, true)),   // falló antes: se reintenta
        ];
        assert_eq!(tabs_to_start(&tabs), vec![1, 5]);
        assert_eq!(tabs_to_stop(&tabs), vec![2]);
        assert!(tabs_to_start(&[]).is_empty() && tabs_to_stop(&[]).is_empty());
    }

    #[test]
    fn detener_con_ctrl_c_no_es_un_fallo() {
        assert!(!is_failure(0) && !is_failure(130) && !is_failure(143));
        assert!(is_failure(1) && is_failure(137) && is_failure(127));
    }

    #[test]
    fn resumen_omite_lo_que_vale_cero() {
        let txt = |p: Vec<(String, bool)>| p.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" · ");
        assert_eq!(txt(summary_parts(3, 4, 1)), "3/4 corriendo · 1 falló");
        assert_eq!(txt(summary_parts(4, 4, 0)), "4/4 corriendo");
        assert_eq!(txt(summary_parts(0, 4, 2)), "2 fallaron");
        assert!(summary_parts(0, 4, 0).is_empty());
        // Sólo «falló» va en color de error.
        assert_eq!(summary_parts(3, 4, 1).iter().map(|p| p.1).collect::<Vec<_>>(), vec![false, true]);
        let tabs = [(1, st(true, true, true, false)), (2, st(true, true, false, true)), (3, st(true, true, true, false))];
        assert_eq!(txt(summary_of(&tabs)), "2/3 corriendo · 1 falló");
    }

    #[test]
    fn segunda_linea_por_prioridad() {
        use StatusLine::*;
        assert_eq!(status_line(true, true, true, true), Some(Needs));
        assert_eq!(status_line(false, true, true, true), Some(Services));
        assert_eq!(status_line(false, false, true, true), Some(LastCommand));
        assert_eq!(status_line(false, false, false, true), None);
        assert_eq!(status_line(false, false, true, false), None);
    }

    #[test]
    fn transicion_a_necesita_se_avisa_una_sola_vez() {
        let set = |v: &[u64]| v.iter().copied().collect::<HashSet<u64>>();
        assert_eq!(new_needs(&set(&[]), &set(&[2])), vec![2]);
        // Sigue pausada: no hay transición nueva.
        assert!(new_needs(&set(&[2]), &set(&[2])).is_empty());
        assert_eq!(new_needs(&set(&[2]), &set(&[2, 5, 3])), vec![3, 5]);
        // Sale y vuelve a entrar: avisa de nuevo.
        assert!(new_needs(&set(&[2]), &set(&[])).is_empty());
        assert_eq!(new_needs(&set(&[]), &set(&[2])), vec![2]);
    }

    #[test]
    fn aviso_solo_si_no_la_estas_viendo() {
        assert!(should_notify_needs(true, false, true)); // ventana sin foco
        assert!(should_notify_needs(true, true, false)); // otra pestaña
        assert!(!should_notify_needs(true, true, true)); // la estás viendo
        assert!(!should_notify_needs(false, false, false)); // ajuste apagado
    }

    #[test]
    fn url_local_de_vite_next_nest_y_node() {
        let vite = find_server_url("  ➜  Local:   http://localhost:5173/").unwrap();
        assert_eq!((vite.port, vite.url.as_str()), (5173, "http://localhost:5173/"));
        assert_eq!(vite.label(), "localhost:5173");
        let net = find_server_url("  ➜  Network: http://192.168.1.20:5173/");
        assert_eq!(net, None);
        let next = find_server_url("   - Local:        http://localhost:3000").unwrap();
        assert_eq!(next.port, 3000);
        let nest = find_server_url("[Nest] 123  - 12/14/2026  LOG Application is running on: http://[::1]:3001").unwrap();
        assert_eq!((nest.port, nest.url.as_str()), (3001, "http://[::1]:3001"));
        let node = find_server_url("Server listening on http://0.0.0.0:8080/api/v1").unwrap();
        assert_eq!(node.url, "http://localhost:8080/api/v1");
        let ip = find_server_url("ready at http://127.0.0.1:4000.").unwrap();
        assert_eq!(ip.url, "http://127.0.0.1:4000");
        assert_eq!(find_server_url("see https://example.com:443/docs"), None);
        assert_eq!(find_server_url("http://localhost/sin-puerto"), None);
        assert_eq!(find_server_url("http://localhost:99999"), None);
        assert_eq!(find_server_url("nada que ver"), None);
    }

    #[test]
    fn puerto_ocupado_en_salidas_reales() {
        let node = "Error: listen EADDRINUSE: address already in use :::3000";
        assert_eq!(find_port_busy(node), Some(Some(3000)));
        let nest = "[Nest] 4242  - 12/14/2026, 10:00:01 AM   ERROR [ExceptionHandler] Error: listen EADDRINUSE: address already in use :::3000";
        assert_eq!(find_port_busy(nest), Some(Some(3000)));
        let next = "⨯ Error: listen EADDRINUSE: address already in use 127.0.0.1:3000";
        assert_eq!(find_port_busy(next), Some(Some(3000)));
        let vite = "Error: Port 5173 is already in use";
        assert_eq!(find_port_busy(vite), Some(Some(5173)));
        assert_eq!(find_port_busy("  port: 8080"), None);
        assert_eq!(find_port_busy("Something is already running on port 3000."), Some(Some(3000)));
        assert_eq!(find_port_busy("listen tcp :8080: bind: address already in use"), Some(Some(8080)));
        assert_eq!(
            find_port_busy("error while attempting to bind on address ('127.0.0.1', 8000): address already in use"),
            Some(Some(8000))
        );
        assert_eq!(find_port_busy("OSError: Address already in use"), Some(None));
        assert_eq!(find_port_busy("code: 'EADDRINUSE',"), Some(None));
        // Vite sigue con otro puerto: no es un error.
        assert_eq!(find_port_busy("Port 5173 is in use, trying another one..."), None);
        assert_eq!(find_port_busy("   ✓ Ready in 1.2s"), None);
        assert_eq!(find_port_busy("export default function support() {}"), None);
    }

    fn feed(info: &mut ServerInfo, version: u64, dropped: usize, lines: &[&str]) {
        info.scan(version, dropped, lines.len(), |i| lines[i].to_string());
    }

    #[test]
    fn analiza_solo_lineas_nuevas_y_conserva_el_puerto_ocupado() {
        let mut s = ServerInfo::default();
        feed(&mut s, 1, 0, &["> dev", "  Local: http://local"]); // línea incompleta
        assert_eq!(s.url, None);
        feed(&mut s, 2, 0, &["> dev", "  Local: http://localhost:5173/", ""]);
        assert_eq!(s.url.as_ref().map(|u| u.port), Some(5173));
        // Mismo version: no se vuelve a analizar.
        s.url = None;
        feed(&mut s, 2, 0, &["> dev", "  Local: http://localhost:5173/", ""]);
        assert_eq!(s.url, None);
        // Recorte del buffer: los índices siguen siendo coherentes.
        feed(&mut s, 3, 2, &["  Local: http://localhost:5173/", "", "Error: listen EADDRINUSE: address already in use :::5173"]);
        assert_eq!(s.busy, Some(Some(5173)));
        // Al terminar, la URL se va y el puerto ocupado se queda.
        s.end_command();
        assert_eq!((s.url.clone(), s.busy), (None, Some(Some(5173))));
        s.reset();
        assert_eq!(s.busy, None);
        // Un servidor que levanta después borra el aviso de puerto.
        feed(&mut s, 1, 0, &["Error: Port 3000 is already in use", "ready: http://localhost:3001"]);
        assert_eq!(s.busy, None);
        assert_eq!(s.url.map(|u| u.port), Some(3001));
    }

    #[test]
    fn etiquetas_de_puerto_ocupado() {
        assert_eq!(busy_label(Some(3000)), "Puerto 3000 ocupado");
        assert_eq!(busy_label(None), "Puerto ocupado");
    }
}
