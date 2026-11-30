//! A real shell in a pseudo-terminal, with shell integration so that each
//! command becomes a block.

use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::stream::{Performer, Stream};

const ZSH_ENV: &str = r#"# Promsole shell integration (zsh)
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

const BASH_RC: &str = r#"# Promsole shell integration (bash)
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

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("TS_DATA_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let base = dirs::data_dir().unwrap_or_else(|| std::env::temp_dir());
    let dir = base.join("Promsole");
    // Migrate data saved under the app's previous name.
    let old = base.join("Terminal Studio");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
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
    Ok(())
}

pub fn user_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into())
}

pub struct Shell {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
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
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(&shell);
        if name == "zsh" {
            cmd.arg("-l");
            if let Ok(z) = std::env::var("ZDOTDIR") {
                cmd.env("TS_USER_ZDOTDIR", z);
            }
            cmd.env("ZDOTDIR", dir.join("shell").join("zsh"));
        } else if name == "bash" {
            cmd.arg("--rcfile");
            cmd.arg(dir.join("shell").join("bashrc"));
            cmd.arg("-i");
        } else {
            cmd.arg("-l");
        }
        let cwd = if cwd.is_dir() { cwd.to_path_buf() } else { dirs::home_dir().unwrap_or_default() };
        cmd.cwd(&cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Promsole");
        cmd.env_remove("TERM_SESSION_ID");
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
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
            writer,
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
            let _ = self.writer.write_all(bytes);
            let _ = self.writer.flush();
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

    /// Parse whatever the shell sent. Returns true if anything arrived.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        let mut budget: usize = 4 * 1024 * 1024;
        loop {
            match self.rx.try_recv() {
                Ok(bytes) => {
                    any = true;
                    self.screen.process(&bytes);
                    self.parser.advance(&mut Performer { s: &mut self.stream }, &bytes);
                    budget = budget.saturating_sub(bytes.len());
                    if budget == 0 {
                        break;
                    }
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
