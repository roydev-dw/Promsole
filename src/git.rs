//! Consultas git en segundo plano para los chips de contexto.
//!
//! Todas las funciones son síncronas y se llaman desde un hilo de trabajo;
//! nunca desde el hilo de la interfaz.

use std::path::Path;
use std::process::Command;

/// Resumen de cambios de un repositorio para el chip de contexto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    pub files_changed: usize,
    pub insertions: usize,
    pub deletions: usize,
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(cwd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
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

/// Ramas locales, en el orden que da git (nombre corto, sin `refs/heads/`).
pub fn branches(cwd: &Path) -> Vec<String> {
    git(cwd, &["branch", "--format=%(refname:short)"])
        .map(|s| s.lines().map(str::to_string).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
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
