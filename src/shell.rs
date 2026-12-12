//! A real shell in a pseudo-terminal, with shell integration so that each
//! command becomes a block.

use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::stream::{Performer, Stream};

/// Marcadores de integración que entiende `stream.rs`, en bytes reales.
/// El hook de zsh los escribe con los escapes de `printf` (`\e`, `\a`) y el
/// script de PowerShell usa exactamente estas mismas secuencias.
const OSC_PROMPT_START: &str = "\x1b]133;A\x07";
const OSC_COMMAND_START: &str = "\x1b]133;C\x07";
/// Prefijo: va seguido del código de salida y de `OSC_BEL`.
const OSC_COMMAND_END: &str = "\x1b]133;D;";
/// Prefijo: va seguido de `file://<host>/<ruta>` y de `OSC_BEL`.
const OSC_CWD: &str = "\x1b]7;file://";
const OSC_BEL: &str = "\x07";

const ZSH_ENV: &str = r#"# Void shell integration (zsh)
__ts_zdotdir="$ZDOTDIR"
ZDOTDIR="${TS_USER_ZDOTDIR:-$HOME}"
[ -f "$ZDOTDIR/.zshenv" ] && source "$ZDOTDIR/.zshenv"
TS_USER_ZDOTDIR="$ZDOTDIR"
ZDOTDIR="$__ts_zdotdir"
"#;

const ZSH_PROFILE: &str = r#"__ts_zdotdir="$ZDOTDIR"; ZDOTDIR="$TS_USER_ZDOTDIR"
[ -f "$ZDOTDIR/.zprofile" ] && source "$ZDOTDIR/.zprofile"
TS_USER_ZDOTDIR="$ZDOTDIR"; ZDOTDIR="$__ts_zdotdir"
"#;

const ZSH_RC: &str = r#"__ts_zdotdir="$ZDOTDIR"; ZDOTDIR="$TS_USER_ZDOTDIR"
[ -f "$ZDOTDIR/.zshrc" ] && source "$ZDOTDIR/.zshrc"
TS_USER_ZDOTDIR="$ZDOTDIR"; ZDOTDIR="$__ts_zdotdir"
unsetopt PROMPT_SP 2>/dev/null
__ts_save_status() { __ts_status=$?; }
__ts_node_version() {
  if [ -n "${NVM_BIN:-}" ]; then
    local d="${NVM_BIN%/bin}"
    printf '%s' "${d##*/}"
    return
  fi
  if command -v node >/dev/null 2>&1; then
    node --version 2>/dev/null
  fi
}
__ts_precmd() {
  PROMPT=''; RPROMPT=''; PS2=''
  printf '\e]133;D;%s\a' "${__ts_status:-0}"
  printf '\e]7;file://%s%s\a' "${HOST}" "${PWD// /%20}"
  printf '\e]6973;git;%s\a' "$(command git rev-parse --abbrev-ref HEAD 2>/dev/null)"
  printf '\e]6974;%s\a' "$(__ts_node_version)"
  printf '\e]133;A\a'
}
__ts_preexec() { printf '\e]133;C\a'; }
precmd_functions=(__ts_save_status $precmd_functions __ts_precmd)
preexec_functions+=(__ts_preexec)
PROMPT=''; RPROMPT=''; PS2=''
"#;

const ZSH_LOGIN: &str = r#"__ts_zdotdir="$ZDOTDIR"; ZDOTDIR="$TS_USER_ZDOTDIR"
[ -f "$ZDOTDIR/.zlogin" ] && source "$ZDOTDIR/.zlogin"
ZDOTDIR="$TS_USER_ZDOTDIR"
"#;

const BASH_RC: &str = r#"# Void shell integration (bash)
if [ -f "$HOME/.bash_profile" ]; then source "$HOME/.bash_profile";
elif [ -f "$HOME/.bashrc" ]; then source "$HOME/.bashrc"; fi
__ts_node_version() {
  if [ -n "${NVM_BIN:-}" ]; then
    local d="${NVM_BIN%/bin}"
    printf '%s' "${d##*/}"
    return
  fi
  if command -v node >/dev/null 2>&1; then
    node --version 2>/dev/null
  fi
}
__ts_preexec() {
  [ -n "$COMP_LINE" ] && return
  [ "$__ts_in_cmd" = 1 ] && return
  [ "$BASH_COMMAND" = "__ts_precmd" ] && return
  __ts_in_cmd=1
  printf '\e]133;C\a'
}
__ts_precmd() {
  local ec=$__ts_last
  __ts_in_cmd=0
  printf '\e]133;D;%s\a' "$ec"
  printf '\e]7;file://%s%s\a' "$HOSTNAME" "${PWD// /%20}"
  printf '\e]6973;git;%s\a' "$(command git rev-parse --abbrev-ref HEAD 2>/dev/null)"
  printf '\e]6974;%s\a' "$(__ts_node_version)"
  printf '\e]133;A\a'
  PS1=''; PS2=''
  __ts_in_cmd=2
}
__ts_in_cmd=1
PROMPT_COMMAND="__ts_last=\$?; ${PROMPT_COMMAND:+$PROMPT_COMMAND;} __ts_precmd"
trap '[ "$__ts_in_cmd" = 2 ] && __ts_in_cmd=0; __ts_preexec' DEBUG
PS1=''; PS2=''
"#;

/// Plantilla del script de integración para PowerShell. Los tokens `__PS_*__` se
/// sustituyen por los bytes reales de los marcadores al generar el script, para
/// que zsh y PowerShell emitan exactamente lo mismo que espera `stream.rs`.
const PS_INTEGRATION_TEMPLATE: &str = r##"# Void shell integration (PowerShell)
# Generado por Void. No editar a mano.

function global:prompt {
    # Fin del comando anterior: OSC 133;D;<code> BEL.
    # $LASTEXITCODE manda para comandos nativos; $? para cmdlets de PowerShell.
    $code = 0
    if ($null -ne $global:LASTEXITCODE) {
        $code = [int]$global:LASTEXITCODE
    } elseif (-not $?) {
        $code = 1
    }
    $global:LASTEXITCODE = $null
    [Console]::Write("__PS_D__$code__PS_BEL__")

    # Directorio de trabajo: OSC 7;file://<equipo>/<ruta con />. La barra
    # inicial se añade al juntar el host con la unidad (C:/... -> /C:/...).
    $path = (Get-Location).Path.Replace('\', '/').Replace(' ', '%20')
    $hostName = $env:COMPUTERNAME
    [Console]::Write("__PS_CWD__$hostName/$path__PS_BEL__")

    # Prompt listo: OSC 133;A BEL.
    [Console]::Write("__PS_A__")
    return "$($executionContext.SessionState.Path.CurrentLocation)> "
}

# PSReadLine no está disponible en todas las ediciones: si está, enganchamos
# Enter para avisar antes de ejecutar (OSC 133;C BEL) y luego aceptar la línea.
if (Get-Module -ListAvailable -Name PSReadLine) {
    Import-Module PSReadLine -ErrorAction SilentlyContinue
    if (Get-Command -Name Set-PSReadLineKeyHandler -ErrorAction SilentlyContinue) {
        Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
            [Console]::Write("__PS_C__")
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
        }
    }
}
"##;

/// Devuelve el script de integración de PowerShell con los marcadores reales.
/// Función pura: no depende del sistema operativo ni del entorno.
pub fn powershell_integration_script() -> String {
    PS_INTEGRATION_TEMPLATE
        .replace("__PS_A__", OSC_PROMPT_START)
        .replace("__PS_C__", OSC_COMMAND_START)
        .replace("__PS_D__", OSC_COMMAND_END)
        .replace("__PS_CWD__", OSC_CWD)
        .replace("__PS_BEL__", OSC_BEL)
}

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("TS_DATA_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let base = dirs::data_dir().unwrap_or_else(|| std::env::temp_dir());
    migrate_data_dir(&base)
}

/// Devuelve `base/Void`; si no existe, le renombra los datos guardados bajo
/// los nombres anteriores de la app (`Promsole`, y antes `Terminal Studio`).
fn migrate_data_dir(base: &Path) -> PathBuf {
    let dir = base.join("Void");
    if !dir.exists() {
        for old in ["Promsole", "Terminal Studio"] {
            let old = base.join(old);
            if old.is_dir() {
                let _ = std::fs::rename(&old, &dir);
                break;
            }
        }
    }
    dir
}

fn write_integration(dir: &Path) -> std::io::Result<()> {
    let zdir = dir.join("shell").join("zsh");
    std::fs::create_dir_all(&zdir)?;
    std::fs::write(zdir.join(".zshenv"), ZSH_ENV)?;
    std::fs::write(zdir.join(".zprofile"), ZSH_PROFILE)?;
    std::fs::write(zdir.join(".zshrc"), ZSH_RC)?;
    std::fs::write(zdir.join(".zlogin"), ZSH_LOGIN)?;
    std::fs::write(dir.join("shell").join("bashrc"), BASH_RC)?;
    // Mismo script en todos los sistemas: en Windows lo usa PowerShell y en
    // los demás queda disponible sin coste para fines de depuración.
    std::fs::write(dir.join("void-integration.ps1"), powershell_integration_script())?;
    Ok(())
}

/// En Unix se respeta $SHELL (con zsh como respaldo).
#[cfg(not(windows))]
pub fn user_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into())
}

/// En Windows no hay $SHELL: se usa pwsh.exe si está en algún directorio de
/// %PATH% (separador ';'), si no powershell.exe. `Settings` no tiene campo de
/// shell (se añadirá en otra tarea), así que no se consulta aquí.
#[cfg(windows)]
pub fn user_shell() -> String {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join("pwsh.exe").is_file() {
                return "pwsh.exe".into();
            }
        }
    }
    "powershell.exe".into()
}

/// Tiempo máximo que `poll` dedica a un panel en un cuadro.
pub const POLL_TIME_BUDGET: Duration = Duration::from_millis(8);
/// Bytes máximos que `poll` procesa para un panel en un cuadro.
pub const POLL_BYTE_BUDGET: usize = 256 * 1024;
/// Trozos de salida (de hasta 64 KB) que el hilo lector puede dejar en cola
/// antes de bloquearse; así el pty aplica contrapresión al programa.
const READ_QUEUE_CHUNKS: usize = 64;

/// ¿Se sigue procesando salida este cuadro? Función pura: sólo mientras no se
/// agote ni el tiempo ni el presupuesto de bytes (lo que ocurra primero).
pub fn keep_polling(elapsed: Duration, bytes: usize, time: Duration, max_bytes: usize) -> bool {
    elapsed < time && bytes < max_bytes
}

pub struct Shell {
    master: Box<dyn MasterPty + Send>,
    /// Canal hacia el hilo que escribe en el pty: la UI nunca bloquea.
    write_tx: Sender<Vec<u8>>,
    /// Quedó salida sin procesar por agotar el presupuesto del cuadro.
    pub backlog: bool,
    child: Box<dyn Child + Send + Sync>,
    rx: Receiver<Vec<u8>>,
    parser: vte::Parser,
    pub stream: Stream,
    /// Full-screen mirror of the terminal, shown while a program uses the
    /// alternate screen (vim, top, less...).
    pub screen: vt100::Parser,
    pub alive: bool,
    pub rows: u16,
    pub cols: u16,
    pub shell_name: String,
}

impl Shell {
    pub fn spawn(cwd: &Path, rows: u16, cols: u16, ctx: egui::Context) -> Result<Self, String> {
        let dir = data_dir();
        let _ = write_integration(&dir);
        let shell = user_shell();
        let name = Path::new(&shell)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "zsh".into());
        let lower = name.to_ascii_lowercase();
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(&shell);
        if lower == "zsh" {
            cmd.arg("-l");
            if let Ok(z) = std::env::var("ZDOTDIR") {
                cmd.env("TS_USER_ZDOTDIR", z);
            }
            cmd.env("ZDOTDIR", dir.join("shell").join("zsh"));
        } else if lower == "bash" {
            cmd.arg("--rcfile");
            cmd.arg(dir.join("shell").join("bashrc"));
            cmd.arg("-i");
        } else if matches!(lower.as_str(), "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe") {
            // El script define `prompt` y el manejador de Enter, que emiten los
            // mismos marcadores que el hook de zsh. -NoExit mantiene la sesión
            // interactiva después de ejecutarlo.
            cmd.arg("-NoLogo");
            cmd.arg("-NoExit");
            cmd.arg("-ExecutionPolicy");
            cmd.arg("Bypass");
            cmd.arg("-File");
            cmd.arg(dir.join("void-integration.ps1"));
        } else if matches!(lower.as_str(), "cmd" | "cmd.exe") {
            // cmd.exe no entiende nuestras secuencias: se lanza sin integración.
        } else {
            cmd.arg("-l");
        }
        let cwd = if cwd.is_dir() { cwd.to_path_buf() } else { dirs::home_dir().unwrap_or_default() };
        cmd.cwd(&cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Void");
        cmd.env_remove("TERM_SESSION_ID");
        // Control remoto: `"$VOID_CLI" ctl …` habla con esta instancia. Se siguen
        // exportando PROMSOLE_* con los mismos valores por las skills ya instaladas.
        let control = crate::control::server::instance_file();
        if let Ok(exe) = std::env::current_exe() {
            cmd.env("VOID_CLI", &exe);
            cmd.env("PROMSOLE_CLI", exe);
        }
        cmd.env("VOID_CONTROL", &control);
        cmd.env("PROMSOLE_CONTROL", control);
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(READ_QUEUE_CHUNKS);
        // Escritura en un hilo aparte: `write_all` bloquea si el programa no
        // lee su entrada. El hilo termina cuando se suelta `write_tx` (al
        // cerrar el shell) o cuando el pty ya no acepta escrituras.
        let (write_tx, write_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let mut writer = writer;
        std::thread::spawn(move || {
            while let Ok(bytes) = write_rx.recv() {
                if writer.write_all(&bytes).is_err() || writer.flush().is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            ctx.request_repaint();
        });
        let mut stream = Stream::default();
        stream.set_rows(rows);
        Ok(Self {
            master: pair.master,
            write_tx,
            backlog: false,
            child,
            rx,
            parser: vte::Parser::new(),
            stream,
            screen: vt100::Parser::new(nz(rows), nz(cols), 0),
            alive: true,
            rows,
            cols,
            shell_name: name,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) {
        if self.alive {
            let _ = self.write_tx.send(bytes.to_vec());
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(10);
        if rows == self.rows && cols == self.cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        self.stream.set_rows(rows);
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        self.screen.set_size(nz(rows), nz(cols));
    }

    /// Parse whatever the shell sent, sin pasar de `POLL_TIME_BUDGET`,
    /// `POLL_BYTE_BUDGET` ni `deadline`. Si queda salida, `backlog` queda en
    /// true para que quien llama pida otro cuadro. Devuelve true si llegó algo.
    pub fn poll(&mut self, deadline: Instant) -> bool {
        let mut any = false;
        let start = Instant::now();
        // Piso de 1 ms: un panel nunca se queda sin atender por el tope global.
        let time = POLL_TIME_BUDGET
            .min(deadline.saturating_duration_since(start))
            .max(Duration::from_millis(1));
        let mut bytes_done: usize = 0;
        self.backlog = false;
        loop {
            if !keep_polling(start.elapsed(), bytes_done, time, POLL_BYTE_BUDGET) {
                // Puede que no quede nada; `backlog` se afina con try_recv abajo.
                self.backlog = true;
                break;
            }
            match self.rx.try_recv() {
                Ok(bytes) => {
                    any = true;
                    self.screen.process(&bytes);
                    self.parser.advance(&mut Performer { s: &mut self.stream }, &bytes);
                    if std::mem::take(&mut self.stream.cursor_query) {
                        // shortcut: posición al final del trozo, no en el punto exacto del 6n; basta para ConPTY y prompts.
                        let (r, c) = self.screen.screen().cursor_position();
                        self.stream.replies.extend_from_slice(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
                    }
                    bytes_done += bytes.len();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.alive {
                        self.alive = false;
                        any = true;
                    }
                    break;
                }
            }
        }
        if !self.stream.replies.is_empty() {
            let replies = std::mem::take(&mut self.stream.replies);
            self.write(&replies);
        }
        any
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        self.alive = false;
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::Marker;

    fn temp_base(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("void-rift-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn migra_promsole_a_void_conservando_archivos() {
        let base = temp_base("migra-promsole");
        std::fs::create_dir_all(base.join("Promsole")).unwrap();
        std::fs::write(base.join("Promsole").join("session.json"), "datos").unwrap();
        let dir = migrate_data_dir(&base);
        assert_eq!(dir, base.join("Void"));
        assert_eq!(std::fs::read_to_string(dir.join("session.json")).unwrap(), "datos");
        assert!(!base.join("Promsole").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migracion_no_pisa_void_existente() {
        let base = temp_base("no-pisa");
        std::fs::create_dir_all(base.join("Void")).unwrap();
        std::fs::write(base.join("Void").join("a.json"), "nuevo").unwrap();
        std::fs::create_dir_all(base.join("Promsole")).unwrap();
        std::fs::write(base.join("Promsole").join("a.json"), "viejo").unwrap();
        let dir = migrate_data_dir(&base);
        assert_eq!(std::fs::read_to_string(dir.join("a.json")).unwrap(), "nuevo");
        assert!(base.join("Promsole").join("a.json").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migracion_cae_a_terminal_studio() {
        let base = temp_base("terminal-studio");
        std::fs::create_dir_all(base.join("Terminal Studio")).unwrap();
        std::fs::write(base.join("Terminal Studio").join("h.json"), "antiguo").unwrap();
        let dir = migrate_data_dir(&base);
        assert_eq!(std::fs::read_to_string(dir.join("h.json")).unwrap(), "antiguo");
        assert!(!base.join("Terminal Studio").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migracion_sin_nada_no_crea_ni_mueve() {
        let base = temp_base("vacio");
        let dir = migrate_data_dir(&base);
        assert_eq!(dir, base.join("Void"));
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn keep_polling_corta_por_tiempo_o_por_bytes() {
        let t = Duration::from_millis(8);
        assert!(keep_polling(Duration::ZERO, 0, t, 1000));
        assert!(keep_polling(Duration::from_millis(7), 999, t, 1000));
        assert!(!keep_polling(Duration::from_millis(8), 0, t, 1000), "tiempo agotado");
        assert!(!keep_polling(Duration::ZERO, 1000, t, 1000), "bytes agotados");
        assert!(!keep_polling(Duration::from_millis(20), 5000, t, 1000));
    }

    #[test]
    fn powershell_integration_usa_las_mismas_secuencias_que_el_hook_de_zsh() {
        let script = powershell_integration_script();
        // Bytes reales: exactamente lo que stream.rs sabe interpretar.
        assert!(script.contains(OSC_PROMPT_START), "falta OSC 133;A");
        assert!(script.contains(OSC_COMMAND_START), "falta OSC 133;C");
        assert!(script.contains(OSC_COMMAND_END), "falta OSC 133;D;");
        assert!(script.contains(OSC_CWD), "falta OSC 7;file://");
        assert!(!script.contains("__PS_"), "queda algún token sin sustituir");
        // El hook de zsh emite lo mismo con los escapes de printf.
        assert!(ZSH_RC.contains(r"\e]133;A\a"));
        assert!(ZSH_RC.contains(r"\e]133;C\a"));
        assert!(ZSH_RC.contains(r"\e]133;D;%s\a"));
        assert!(ZSH_RC.contains(r"\e]7;file://%s%s\a"));
    }

    #[test]
    fn powershell_integration_lee_estado_y_engancha_enter() {
        let script = powershell_integration_script();
        assert!(script.contains("function global:prompt"));
        assert!(script.contains("$LASTEXITCODE"));
        assert!(script.contains("$?"), "debe consultar $? para cmdlets");
        assert!(script.contains("COMPUTERNAME"));
        assert!(script.contains("Set-PSReadLineKeyHandler -Key Enter"));
        assert!(script.contains("[Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()"));
        // El marcador C se escribe antes de aceptar la línea.
        let c = script.find(OSC_COMMAND_START).unwrap();
        let accept = script.find("AcceptLine()").unwrap();
        assert!(c < accept);
    }

    #[test]
    fn marcadores_de_la_integracion_son_loss_que_espera_el_parser() {
        let bytes = format!(
            "{}{}7{}{}/C:/Users/a%20b{}{}",
            OSC_COMMAND_START, OSC_COMMAND_END, OSC_BEL, OSC_CWD, OSC_BEL, OSC_PROMPT_START
        )
        .into_bytes();
        let mut st = Stream::default();
        let mut parser = vte::Parser::new();
        parser.advance(&mut Performer { s: &mut st }, &bytes);
        assert_eq!(
            st.markers,
            vec![
                Marker::CommandStart,
                Marker::CommandEnd(7),
                Marker::Cwd("/C:/Users/a b".into()),
                Marker::PromptStart,
            ]
        );
    }
}
