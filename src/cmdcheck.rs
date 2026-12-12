//! Resaltado de la línea de comandos: índice de ejecutables/builtins y
//! tokenizador puro que decide el color de cada fragmento mientras se escribe.
//!
//! El índice se arma en segundo plano la primera vez que se dibuja el input y
//! se renueva cada minuto, para que aparezcan los programas instalados
//! mientras la app está abierta. Ninguna consulta hace E/S en el hilo de UI.

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command as ProcCommand, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock, RwLock};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// Caducidad del índice (s): cubre instalaciones nuevas sin recargar en cada tecla.
const REFRESH: Duration = Duration::from_secs(60);
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// PATHEXT que usa Windows cuando la variable de entorno no está definida.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.PS1";

/// Tipo de fragmento de la línea de comandos.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Comando que existe: verde de éxito y negrita.
    Command,
    /// Comando todavía no reconocido: se deja en color normal (no rojo).
    CommandMissing,
    /// `-x`, `--foo`.
    Flag,
    /// Texto entre comillas.
    String,
    /// `|`, `&&`, `||`, `;`, `>`, `<`…
    Operator,
    /// Argumentos, espacios y asignaciones.
    Plain,
}

/// Builtins y palabras clave comunes de zsh/bash. Están disponibles aunque el
/// PATH del proceso sea mínimo (app lanzada desde Finder).
const BUILTINS: &[&str] = &[
    "alias", "bg", "bind", "break", "builtin", "case", "cd", "command", "compdef", "continue",
    "declare", "dirs", "disown", "do", "done", "echo", "elif", "else", "emulate", "env", "esac",
    "eval", "exec", "exit", "export", "false", "fg", "fi", "for", "function", "functions",
    "getopts", "hash", "history", "if", "in", "jobs", "kill", "let", "local", "logout", "popd",
    "printf", "pushd", "pwd", "read", "readonly", "rehash", "return", "select", "set", "setopt",
    "shift", "source", "suspend", "test", "then", "time", "times", "trap", "true", "type",
    "typeset", "ulimit", "umask", "unalias", "unset", "unsetopt", "until", "wait", "whence",
    "while", "zstyle", "[", "[[", "]]",
];

/// Builtins de `cmd.exe`, cmdlets de PowerShell y sus alias. En Windows se
/// resaltan aunque no exista un fichero con ese nombre en el PATH.
const WINDOWS_BUILTINS: &[&str] = &[
    "cd", "chdir", "cls", "color", "copy", "date", "del", "dir", "echo", "endlocal", "erase",
    "exit", "goto", "md", "mkdir", "move", "path", "pause", "popd", "prompt", "pushd", "rd",
    "ren", "rename", "rmdir", "set", "setlocal", "shift", "start", "time", "title", "type",
    "ver", "verify", "vol", "where",
    // Nombres comunes de Unix también disponibles en shells de Windows.
    "ls", "cat", "rm", "clear", "pwd", "cp", "mv",
    // PowerShell: cmdlets y alias cortos.
    "Get-ChildItem", "Set-Location", "Get-Content", "Write-Host", "Get-Command", "Start-Process",
    "New-Item", "Remove-Item", "Copy-Item", "Move-Item", "Test-Path", "Get-Location",
    "Set-Content", "Add-Content", "Select-String", "ForEach-Object", "Where-Object",
    "Sort-Object", "Write-Output", "Resolve-Path",
    "ni", "gci", "sl", "gc", "gcm", "gl", "sp", "mi", "ri",
];

/// En Windows los comandos se comparan sin distinción de mayúsculas. En Unix
/// se conserva el nombre tal cual (los comandos sí son sensibles a mayúsculas).
fn norm_name(s: &str) -> String {
    if cfg!(windows) { s.to_ascii_lowercase() } else { s.to_string() }
}

/// Prefijos que se colorean como comando pero NO consumen el slot del comando
/// real: `sudo npm`, `env FOO=1 npm`, `time npm`, …
const PREFIXES: &[&str] = &["sudo", "env", "time", "nohup", "exec", "command"];

struct CommandIndex {
    names: HashSet<String>,
    built_at: Instant,
}

impl CommandIndex {
    fn builtins_only() -> Self {
        let mut names: Vec<&str> = BUILTINS.to_vec();
        if cfg!(windows) {
            names.extend(WINDOWS_BUILTINS);
        }
        Self {
            names: names.into_iter().map(norm_name).collect(),
            built_at: Instant::now(),
        }
    }

    fn load() -> Self {
        let mut idx = Self::builtins_only();
        let mut dirs: Vec<PathBuf> = path_dirs(std::env::var("PATH").ok().as_deref());
        if let Some(home) = dirs::home_dir() {
            for extra in ["local/bin", "bun/bin", "Library/pnpm", "local/share/pnpm"] {
                dirs.push(home.join(extra));
            }
            // nvm: todas las versiones instaladas + la que apunta `default`.
            if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
                for e in rd.flatten() {
                    dirs.push(e.path().join("bin"));
                }
            }
            if let Ok(v) = std::fs::read_to_string(home.join(".nvm/alias/default")) {
                let v = v.trim();
                if !v.is_empty() {
                    dirs.push(home.join(".nvm/versions/node").join(v).join("bin"));
                }
            }
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        for var in ["PNPM_HOME", "NVM_BIN", "BUN_INSTALL_BIN"] {
            if let Ok(v) = std::env::var(var) {
                dirs.push(PathBuf::from(v));
            }
        }

        #[cfg(not(windows))]
        {
            // Un shell interactivo da el PATH real y alias/funciones del usuario.
            // En Windows no hay `$SHELL -ilc`: se usa directamente PATH/PATHEXT.
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
            if let Some(out) = probe_shell(&shell, probe_script(&shell)) {
                let probe = parse_probe_output(&out);
                dirs.extend(probe.path_dirs);
                idx.names.extend(probe.names.iter().map(|n| norm_name(n)));
            }
        }

        // PATHEXT vacío en Unix: cualquier archivo con bit de ejecución cuenta.
        let pathext = if cfg!(windows) {
            std::env::var("PATHEXT").unwrap_or_else(|_| DEFAULT_PATHEXT.to_string())
        } else {
            String::new()
        };
        let joined = std::env::join_paths(&dirs)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        for name in executables_in(&joined, &pathext, list_executable_names) {
            idx.names.insert(norm_name(&name));
        }
        idx.built_at = Instant::now();
        idx
    }
}

/// Divide un PATH en directorios. Windows usa ';' (las unidades ya usan ':')
/// y Unix ':'. Detectar ';' también permite simular un PATH de Windows en
/// cualquier sistema. Las comillas dobles protegen ';' dentro de una entrada,
/// igual que hace `std::env::split_paths` en Windows.
fn split_path_var(v: &str) -> Vec<PathBuf> {
    if cfg!(windows) || !v.contains(';') {
        // En el sistema real, split_paths ya usa el separador correcto (';' en
        // Windows, ':' en Unix) y respeta las comillas de las entradas.
        return std::env::split_paths(v)
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
    }
    // Sin `#[cfg]`: permite simular un PATH de Windows en macOS/Linux (tests).
    {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        for ch in v.chars() {
            match ch {
                '"' => quoted = !quoted,
                ';' if !quoted => {
                    if !cur.is_empty() {
                        out.push(PathBuf::from(std::mem::take(&mut cur)));
                    }
                }
                _ => cur.push(ch),
            }
        }
        if !cur.is_empty() {
            out.push(PathBuf::from(cur));
        }
        out
    }
}

fn path_dirs(path: Option<&str>) -> Vec<PathBuf> {
    split_path_var(path.unwrap_or_default())
}

#[cfg(not(windows))]
fn probe_script(shell: &str) -> &'static str {
    let zsh = shell.rsplit('/').next().is_some_and(|s| s.contains("zsh"));
    if zsh {
        "printf '__TS_PATH__%s\\n' \"$PATH\"; print -rl -- ${(k)aliases} ${(k)functions} | sed 's/^/__TS_NAME__/'"
    } else {
        "printf '__TS_PATH__%s\\n' \"$PATH\"; alias | sed -E 's/^alias +([^=]+)=.*/__TS_NAME__\\1/'; declare -F | awk '{print \"__TS_NAME__\" $3}'"
    }
}

#[cfg(not(windows))]
#[derive(Debug, Default, PartialEq)]
struct ProbeOutput {
    path_dirs: Vec<PathBuf>,
    names: Vec<String>,
}

#[cfg(not(windows))]
fn parse_probe_output(out: &str) -> ProbeOutput {
    let mut probe = ProbeOutput::default();
    for line in out.lines() {
        if let Some(p) = line.strip_prefix("__TS_PATH__") {
            probe.path_dirs.extend(path_dirs(Some(p)));
        } else if let Some(n) = line.strip_prefix("__TS_NAME__") {
            let n = n.trim();
            if !n.is_empty() {
                probe.names.push(n.to_string());
            }
        }
    }
    probe
}

#[cfg(not(windows))]
fn shell_probe_command(shell: &str, script: &str) -> ProcCommand {
    let mut command = ProcCommand::new(shell);
    command.arg("-ilc").arg(script).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    command
}

/// Ejecuta `$SHELL -ilc <script>` con un tope de tiempo y devuelve stdout.
/// Se usa en un hilo de fondo: un `.zshrc` lento no bloquea la interfaz.
#[cfg(not(windows))]
fn probe_shell(shell: &str, script: &str) -> Option<String> {
    let child = shell_probe_command(shell, script).spawn().ok()?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output().ok());
    });
    match rx.recv_timeout(PROBE_TIMEOUT) {
        Ok(Some(out)) => Some(String::from_utf8_lossy(&out.stdout).to_string()),
        _ => {
            let _ = ProcCommand::new("kill").arg("-9").arg(pid.to_string()).status();
            let _ = rx.recv_timeout(Duration::from_millis(200));
            None
        }
    }
}

fn is_executable(md: &std::fs::Metadata) -> bool {
    if !md.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        md.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Nombres de fichero ejecutables de un directorio. La E/S se aísla aquí para
/// que `executables_in` sea una función pura y se pueda probar con un PATH
/// simulado. En Windows `is_executable` acepta todos los ficheros; el filtro
/// por PATHEXT se aplica después.
fn list_executable_names(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        // `metadata()` del DirEntry no sigue symlinks; los binarios suelen serlos.
        .filter(|e| std::fs::metadata(e.path()).map(|m| is_executable(&m)).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Índice portable de ejecutables a partir de un PATH y su PATHEXT.
///
/// - `path_var` se divide con `;` (Windows) o `:` (Unix) según corresponda.
/// - `pathext` es una lista de extensiones separada por `;`; vacía significa
///   "aceptar todos los nombres" (Unix, donde no hay extensión de ejecutable).
/// - La comparación de extensiones ignora mayúsculas (`git.EXE` cuenta).
/// - El nombre devuelto NO incluye la extensión (`npm.cmd` -> `npm`).
///
/// No tiene `#[cfg]`: la misma lógica se prueba en cualquier sistema.
fn executables_in(
    path_var: &str,
    pathext: &str,
    list_dir: impl Fn(&Path) -> Vec<String>,
) -> HashSet<String> {
    let exts: Vec<String> = pathext
        .split([';', ':'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = s.to_ascii_lowercase();
            if s.starts_with('.') { s } else { format!(".{s}") }
        })
        .collect();
    let mut out = HashSet::new();
    for dir in split_path_var(path_var) {
        for name in list_dir(&dir) {
            if exts.is_empty() {
                out.insert(name);
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if let Some(ext) = exts.iter().find(|ext| lower.ends_with(ext.as_str())) {
                let stem = &name[..name.len() - ext.len()];
                if !stem.is_empty() {
                    out.insert(stem.to_string());
                }
            }
        }
    }
    out
}

fn expand_tilde(word: &str) -> String {
    if word == "~" || word.starts_with("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}{}", home, &word[1..]);
        }
    }
    word.to_string()
}

/// Comprueba un ejecutable por ruta (absoluta, relativa al panel o `~`).
fn path_exists(word: &str, cwd: &Path) -> bool {
    let expanded = expand_tilde(word);
    let p = Path::new(&expanded);
    let full = if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    std::fs::metadata(full).map(|m| is_executable(&m)).unwrap_or(false)
}

static INDEX: OnceLock<RwLock<Option<CommandIndex>>> = OnceLock::new();
static STARTED: Once = Once::new();
static LOADING: AtomicBool = AtomicBool::new(false);

fn index() -> &'static RwLock<Option<CommandIndex>> {
    INDEX.get_or_init(|| RwLock::new(Some(CommandIndex::builtins_only())))
}

fn spawn_refresh() {
    if LOADING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("cmdcheck-index".into())
        .spawn(|| {
            let idx = CommandIndex::load();
            if let Ok(mut guard) = index().write() {
                *guard = Some(idx);
            }
            LOADING.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        LOADING.store(false, Ordering::SeqCst);
    }
}

fn ensure_started() {
    STARTED.call_once(spawn_refresh);
}

/// Llamar al enfocar el input: si pasó más de un minuto, reindexa en segundo plano.
pub fn refresh_if_stale() {
    let stale = index()
        .read()
        .map_or(true, |g| g.as_ref().map_or(true, |i| i.built_at.elapsed() >= REFRESH));
    if stale {
        spawn_refresh();
    }
}

/// ¿Existe `word` como comando ejecutable, builtin, palabra clave, ruta o alias?
pub fn exists(word: &str, cwd: &Path) -> bool {
    ensure_started();
    if word.is_empty() {
        return false;
    }
    // En Windows las rutas usan '\\': también deben resolverse como rutas.
    if word.contains('/') || word.contains('\\') || word.starts_with('.') || word.starts_with('~') {
        return path_exists(word, cwd);
    }
    index()
        .read()
        .map_or(false, |g| g.as_ref().map_or(false, |i| i.names.contains(&norm_name(word))))
}

// ---------------------------------------------------------------- tokenizer

fn is_assignment(word: &str) -> bool {
    let Some((lhs, _)) = word.split_once('=') else { return false };
    let mut chars = lhs.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn operator_len(bytes: &[u8], at: usize) -> usize {
    let rest = &bytes[at..];
    for op in [b"&&".as_slice(), b"||".as_slice(), b">>".as_slice(), b"<<".as_slice(), b"|&".as_slice(), b">&".as_slice()] {
        if rest.starts_with(op) {
            return 2;
        }
    }
    1
}

fn is_separator(op: &str) -> bool {
    matches!(op, "|" | "||" | "&&" | "&" | "|&" | ";" | "\n")
}

fn word_byte(b: u8) -> bool {
    !b.is_ascii_whitespace()
        && !matches!(b, b'|' | b'&' | b';' | b'>' | b'<' | b'\\' | b'\'' | b'"' | b'`' | b'#' | b'(' | b')')
}

/// Tokenizador puro: `check` decide si una palabra es un comando existente.
fn tokenize<F>(line: &str, cwd: &Path, check: F) -> Vec<(Range<usize>, Kind)>
where
    F: Fn(&str, &Path) -> bool,
{
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut expect_cmd = true;
    let mut after_prefix = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'\n' {
                i += 1;
            }
            out.push((start..i, Kind::Plain));
            expect_cmd = true;
            after_prefix = false;
            continue;
        }
        if b.is_ascii_whitespace() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((start..i, Kind::Plain));
            continue;
        }
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            out.push((i..bytes.len(), Kind::Plain));
            break;
        }
        if b == b'\\' && i + 1 < bytes.len() {
            let start = i;
            i += 2;
            out.push((start..i, Kind::Plain));
            continue;
        }
        if matches!(b, b'\'' | b'"' | b'`') {
            let start = i;
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() && quote != b'\'' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((start..i, Kind::String));
            continue;
        }
        if matches!(b, b'|' | b'&' | b';' | b'>' | b'<') {
            let start = i;
            i += operator_len(bytes, i);
            let op = &line[start..i];
            out.push((start..i, Kind::Operator));
            if is_separator(op) {
                expect_cmd = true;
                after_prefix = false;
            }
            continue;
        }

        let start = i;
        while i < bytes.len() && word_byte(bytes[i]) {
            i += 1;
        }
        let word = &line[start..i];
        let kind = if expect_cmd {
            if is_assignment(word) {
                Kind::Plain
            } else if word.starts_with('-') {
                if !after_prefix {
                    expect_cmd = false;
                }
                Kind::Flag
            } else if check(word, cwd) {
                if PREFIXES.contains(&word) {
                    after_prefix = true;
                } else {
                    expect_cmd = false;
                    after_prefix = false;
                }
                Kind::Command
            } else {
                expect_cmd = false;
                after_prefix = false;
                Kind::CommandMissing
            }
        } else if word.starts_with('-') && word.len() > 1 {
            Kind::Flag
        } else {
            Kind::Plain
        };
        out.push((start..i, kind));
    }
    out
}

/// Resaltado con el directorio del panel (resuelve `./script`, `~/bin/x`).
pub fn highlight_in(line: &str, cwd: &Path) -> Vec<(Range<usize>, Kind)> {
    refresh_if_stale();
    tokenize(line, cwd, exists)
}

/// Resaltado con el directorio actual del proceso.
pub fn highlight(line: &str) -> Vec<(Range<usize>, Kind)> {
    highlight_in(line, Path::new("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Árbol de comandos controlado para probar la lógica sin depender del PATH.
    fn kinds(line: &str) -> Vec<(&str, Kind)> {
        tokenize(line, Path::new("/tmp"), |w, _| {
            matches!(w, "pnpm" | "npm" | "npx" | "claude" | "grep" | "sudo" | "env" | "cd" | "ls")
                || w == "./script.sh"
        })
        .into_iter()
        .map(|(r, k)| (&line[r], k))
        .collect()
    }

    fn command_at<'a>(all: &'a [(&'a str, Kind)], text: &str) -> bool {
        all.iter().any(|(s, k)| *s == text && *k == Kind::Command)
    }

    #[cfg(not(windows))]
    fn probe_names_with_rc(shell: &str, rc_file: &str, rc_body: &str) -> Vec<String> {
        let home = std::env::temp_dir().join(format!(
            "void-rift-probe-{}-{}",
            std::process::id(),
            rc_file.trim_start_matches('.')
        ));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join(rc_file), rc_body).unwrap();
        let output = shell_probe_command(shell, probe_script(shell))
            .env("HOME", &home)
            .env("ZDOTDIR", &home)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        parse_probe_output(&String::from_utf8_lossy(&output.stdout)).names
    }

    #[cfg(not(windows))]
    #[test]
    fn zsh_probe_finds_user_aliases_and_functions() {
        if !Path::new("/bin/zsh").exists() {
            return;
        }
        let rc = "alias ll='ls -la'\nalias gs='git status'\ndbx() { echo hi; }\n";
        let names = probe_names_with_rc("/bin/zsh", ".zshrc", rc);
        for expected in ["ll", "gs", "dbx"] {
            assert!(names.iter().any(|n| n == expected), "{expected} missing from {names:?}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn bash_probe_finds_user_aliases_and_functions() {
        if !Path::new("/bin/bash").exists() {
            return;
        }
        let rc = "alias ll='ls -la'\ndbx() { echo hi; }\n";
        let names = probe_names_with_rc("/bin/bash", ".bash_profile", rc);
        for expected in ["ll", "dbx"] {
            assert!(names.iter().any(|n| n == expected), "{expected} missing from {names:?}");
        }
    }

    // Salida de `$SHELL -ilc`, que solo existe fuera de Windows (PATH con ':').
    #[cfg(not(windows))]
    #[test]
    fn parse_probe_output_ignores_rc_noise() {
        let out = "✓ Set display.skin\n__TS_PATH__/usr/bin:/opt/homebrew/bin\nll='ls -la'\n__TS_NAME__dbx\n__TS_NAME__  \n";
        let probe = parse_probe_output(out);
        assert_eq!(probe.names, vec!["dbx".to_string()]);
        assert_eq!(probe.path_dirs, vec![PathBuf::from("/usr/bin"), PathBuf::from("/opt/homebrew/bin")]);
    }

    #[test]
    fn probe_timeout_tolerates_slow_shell_startup() {
        assert!(PROBE_TIMEOUT >= Duration::from_secs(10));
    }

    #[test]
    fn comando_simple_y_flags() {
        let v = kinds("pnpm install --frozen");
        assert!(command_at(&v, "pnpm"));
        assert_eq!(v.iter().find(|(s, _)| *s == "install").map(|(_, k)| *k), Some(Kind::Plain));
        assert_eq!(v.iter().find(|(s, _)| *s == "--frozen").map(|(_, k)| *k), Some(Kind::Flag));
    }

    #[test]
    fn varios_comandos_y_operadores() {
        let v = kinds("FOO=1 npm run dev | grep x && claude");
        for name in ["npm", "grep", "claude"] {
            assert!(command_at(&v, name), "{name} debería ser Command en {v:?}");
        }
        assert_eq!(v.iter().find(|(s, _)| *s == "FOO=1").map(|(_, k)| *k), Some(Kind::Plain));
        assert_eq!(v.iter().filter(|(_, k)| *k == Kind::Operator).count(), 2);
    }

    #[test]
    fn inexistente_es_command_missing() {
        let v = kinds("xyzqq archivo");
        assert_eq!(v.first().map(|(_, k)| *k), Some(Kind::CommandMissing));
        assert_eq!(v.get(1).map(|(_, k)| *k), Some(Kind::Plain));
    }

    #[test]
    fn cadenas_y_operadores() {
        let v = kinds("echo \"a b\" > salida && foo; grep 'x y'");
        assert_eq!(v.iter().find(|(s, _)| *s == "\"a b\"").map(|(_, k)| *k), Some(Kind::String));
        assert_eq!(v.iter().find(|(s, _)| *s == "'x y'").map(|(_, k)| *k), Some(Kind::String));
        for op in [">", "&&", ";"] {
            assert_eq!(v.iter().find(|(s, _)| *s == op).map(|(_, k)| *k), Some(Kind::Operator));
        }
    }

    #[test]
    fn prefijos_no_consumen_comando() {
        let v = kinds("sudo npm run x && env FOO=1 pnpm -r test");
        assert!(command_at(&v, "sudo"));
        assert!(command_at(&v, "env"));
        assert!(command_at(&v, "npm"));
        assert!(command_at(&v, "pnpm"));
    }

    #[test]
    fn builtin_y_ruta() {
        let v = kinds("cd .. && ./script.sh");
        assert!(command_at(&v, "cd"));
        assert!(command_at(&v, "./script.sh"));
    }

    #[test]
    fn rangos_cubren_el_texto() {
        let line = "pnpm install --frozen && xyzqq \"hola\" | grep x";
        let v = tokenize(line, Path::new("."), |w, _| matches!(w, "pnpm" | "grep"));
        let mut last = 0;
        for (r, _) in &v {
            assert_eq!(r.start, last, "hueco o solape en {line:?}");
            last = r.end;
        }
        assert_eq!(last, line.len());
    }

    #[test]
    fn highlight_publico_con_builtins() {
        let v = highlight("echo hola && noexiste123zzz");
        assert!(v.iter().any(|(r, k)| *k == Kind::Command && &"echo hola && noexiste123zzz"[r.clone()] == "echo"));
        assert!(v.iter().any(|(r, k)| *k == Kind::CommandMissing && &"echo hola && noexiste123zzz"[r.clone()] == "noexiste123zzz"));
    }

    #[test]
    fn asignaciones_y_escapes() {
        let v = kinds("A=1 B=2 npm run x");
        assert!(command_at(&v, "npm"));
        for name in ["A=1", "B=2", "run", "x"] {
            assert_eq!(v.iter().find(|(s, _)| *s == name).map(|(_, k)| *k), Some(Kind::Plain));
        }
        assert!(!v.iter().any(|(_, k)| *k == Kind::CommandMissing));
    }

    #[test]
    fn indice_windows_con_pathext() {
        // PATH de Windows simulado: ';' separa (las unidades usan ':').
        let names = executables_in(
            r"C:\Program Files\nodejs;C:\Users\me\AppData\Roaming\npm;C:\Windows",
            DEFAULT_PATHEXT,
            |dir| {
                let d = dir.to_string_lossy();
                if d.contains("nodejs") {
                    vec!["node.exe".into(), "npm.cmd".into()]
                } else if d.contains("Roaming") {
                    vec!["git.EXE".into(), "leer.txt".into()]
                } else {
                    vec![]
                }
            },
        );
        for n in ["node", "npm", "git"] {
            assert!(names.contains(n), "{n} debería estar en {names:?}");
        }
        assert!(!names.contains("leer"), "leer.txt no es ejecutable: {names:?}");
        assert!(!names.contains("leer.txt"));
        assert_eq!(names.len(), 3, "npm.cmd/node.exe/git.EXE: {names:?}");
    }

    #[test]
    fn indice_sin_pathext_acepta_todos_los_nombres() {
        // Unix: los ejecutables no llevan extensión, PATHEXT vacío los acepta.
        let names = executables_in("/usr/local/bin", "", |_| vec!["node".into(), "git".into()]);
        assert_eq!(names, HashSet::from(["node".to_string(), "git".to_string()]));
    }

    #[test]
    fn path_windows_respeta_punto_y_coma_entre_comillas() {
        let dirs = split_path_var(r#"C:\a;"C:\b;c";C:\d"#);
        assert_eq!(dirs.len(), 3, "{dirs:?}");
        assert_eq!(dirs[1], PathBuf::from(r"C:\b;c"));
    }
}
