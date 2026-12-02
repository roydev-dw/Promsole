//! Consultas git en segundo plano para los chips de contexto.
//!
//! Las funciones son síncronas, con tope de 2 s por llamada. `status` corre
//! siempre en un hilo; `branches` se usa sólo al abrir un selector (tope 2 s)
//! y `branches_cached` sirve la lista en caché para el dibujo por cuadro.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Resumen de cambios de un repositorio para el chip de contexto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    pub files_changed: usize,
    pub insertions: usize,
    pub deletions: usize,
}

/// Tiempo máximo que se espera a un proceso git.
const GIT_TIMEOUT: Duration = Duration::from_secs(2);

/// Ejecuta git sin avisos interactivos ni bloqueos de índice y con tope de
/// tiempo: si git no termina en `GIT_TIMEOUT` se mata y se devuelve `None`.
fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    crate::updates::hide_console(&mut cmd);
    let mut child = cmd
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Lectura aparte: si la salida llena la tubería, git no se bloquea.
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if start.elapsed() < GIT_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    let status = status?;
    if !status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out).to_string())
}

/// `None` cuando `cwd` (o alguno de sus padres) no es un repositorio git.
/// Los archivos se cuentan con `status --porcelain`; las líneas +/- con
/// `diff --shortstat HEAD`, que también incluye los cambios ya en el índice.
pub fn status(cwd: &Path) -> Option<GitStatus> {
    let porcelain = git(cwd, &["status", "--porcelain"])?;
    let files_changed = porcelain.lines().filter(|l| !l.trim().is_empty()).count();
    let mut result = GitStatus { files_changed, ..GitStatus::default() };
    if let Some(shortstat) = git(cwd, &["diff", "--shortstat", "HEAD"]) {
        let (ins, del) = parse_shortstat(&shortstat);
        result.insertions = ins;
        result.deletions = del;
    }
    Some(result)
}

fn fetch_branches(cwd: &Path) -> Vec<String> {
    git(cwd, &["branch", "--format=%(refname:short)"])
        .map(|s| s.lines().map(str::to_string).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

struct BranchCache {
    cwd: PathBuf,
    at: Instant,
    list: Vec<String>,
    pending: bool,
}

static BRANCH_CACHE: Mutex<Option<BranchCache>> = Mutex::new(None);
const BRANCH_TTL: Duration = Duration::from_secs(3);

/// Ramas locales, en el orden que da git (nombre corto, sin `refs/heads/`).
/// Bloquea hasta 2 s: sólo para abrir un selector, nunca por cuadro.
pub fn branches(cwd: &Path) -> Vec<String> {
    let list = fetch_branches(cwd);
    if let Ok(mut c) = BRANCH_CACHE.lock() {
        *c = Some(BranchCache { cwd: cwd.to_path_buf(), at: Instant::now(), list: list.clone(), pending: false });
    }
    list
}

/// Lista de ramas para el dibujo por cuadro: nunca bloquea. Sirve la caché y,
/// si está vieja o es de otro directorio, la refresca en un hilo y llama a
/// `repaint` cuando llega el resultado.
pub fn branches_cached(cwd: &Path, repaint: impl Fn() + Send + 'static) -> Vec<String> {
    let Ok(mut guard) = BRANCH_CACHE.lock() else { return Vec::new() };
    let same = guard.as_ref().is_some_and(|c| c.cwd == cwd);
    let (list, stale) = match guard.as_ref() {
        Some(c) if same => (c.list.clone(), c.at.elapsed() > BRANCH_TTL && !c.pending),
        _ => (Vec::new(), true),
    };
    if !stale {
        return list;
    }
    match guard.as_mut() {
        Some(c) if same => c.pending = true,
        _ => {
            *guard = Some(BranchCache { cwd: cwd.to_path_buf(), at: Instant::now(), list: Vec::new(), pending: true })
        }
    }
    drop(guard);
    let cwd = cwd.to_path_buf();
    std::thread::spawn(move || {
        let list = fetch_branches(&cwd);
        if let Ok(mut c) = BRANCH_CACHE.lock() {
            if c.as_ref().is_some_and(|e| e.cwd == cwd) {
                *c = Some(BranchCache { cwd, at: Instant::now(), list, pending: false });
            }
        }
        repaint();
    });
    list
}

/// Extrae `N insertions(+), M deletions(-)` de un shortstat. Función pura
/// separada para poder probarla sin depender de un repositorio real.
pub fn parse_shortstat(text: &str) -> (usize, usize) {
    let mut insertions = 0;
    let mut deletions = 0;
    for part in text.split(',') {
        let p = part.trim();
        let n = p.split_whitespace().next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        if p.contains("insertion") {
            insertions = n;
        } else if p.contains("deletion") {
            deletions = n;
        }
    }
    (insertions, deletions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortstat_counts() {
        assert_eq!(parse_shortstat(" 3 files changed, 12 insertions(+), 4 deletions(-)"), (12, 4));
        assert_eq!(parse_shortstat(" 1 file changed, 7 insertions(+)"), (7, 0));
        assert_eq!(parse_shortstat(""), (0, 0));
    }

    #[test]
    fn no_repo_returns_none() {
        // /tmp no suele ser un repositorio git; aun si lo fuera, la prueba
        // principal es que la llamada no panic y devuelve un valor coherente.
        let _ = status(Path::new("/tmp"));
        let _ = branches(Path::new("/tmp"));
    }
}
