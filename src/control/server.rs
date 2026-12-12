//! Servidor de control remoto: escucha solo en loopback, exige token y
//! entrega cada pedido a la app por un canal.

use super::proto::{Envelope, Request, err};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const REPLY_TIMEOUT: Duration = Duration::from_secs(130);
/// Tiempo máximo para recibir el pedido (antes de autenticar).
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Tamaño máximo del pedido (antes de autenticar).
const MAX_LINE: u64 = 1024 * 1024;

pub struct Incoming {
    pub req: Request,
    pub reply: Sender<serde_json::Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ControlInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

pub struct ControlServer {
    pub rx: Receiver<Incoming>,
    instance: PathBuf,
    latest: PathBuf,
    pid: u32,
}

pub fn instance_file() -> PathBuf {
    crate::shell::data_dir().join(format!("control-{}.json", std::process::id()))
}

pub fn latest_file() -> PathBuf {
    crate::shell::data_dir().join("control.json")
}

/// 32 bytes aleatorios en hexadecimal (64 caracteres).
pub fn new_token() -> String {
    let mut buf = [0u8; 32];
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut filled = false;
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            filled = f.read_exact(&mut buf).is_ok();
        }
    }
    if !filled {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for (i, chunk) in buf.chunks_mut(8).enumerate() {
            let mut h = RandomState::new().build_hasher();
            h.write_u128(nanos);
            h.write_u32(std::process::id());
            h.write_usize(i);
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    #[cfg(unix)]
    {
        // `mode` solo aplica al crear; si el archivo ya existía, lo forzamos.
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(data)
}

pub fn start(ctx: egui::Context) -> std::io::Result<ControlServer> {
    let dir = crate::shell::data_dir();
    start_at(&dir, Some(ctx))
}

pub fn start_at(dir: &Path, ctx: Option<egui::Context>) -> std::io::Result<ControlServer> {
    std::fs::create_dir_all(dir)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let pid = std::process::id();
    let token = new_token();
    let info = ControlInfo { port, token: token.clone(), pid };
    let data = serde_json::to_vec(&info).map_err(std::io::Error::other)?;
    let instance = dir.join(format!("control-{pid}.json"));
    let latest = dir.join("control.json");
    write_private(&instance, &data)?;
    write_private(&latest, &data)?;

    let (tx, rx) = mpsc::channel::<Incoming>();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let tx = tx.clone();
            let token = token.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || handle(stream, &token, tx, ctx));
        }
    });

    Ok(ControlServer { rx, instance, latest, pid })
}

fn handle(stream: TcpStream, token: &str, tx: Sender<Incoming>, ctx: Option<egui::Context>) {
    if stream.set_read_timeout(Some(READ_TIMEOUT)).is_err() {
        return;
    }
    let Ok(read_half) = stream.try_clone() else { return };
    let mut writer = stream;
    let mut line = String::new();
    // Sin newline (demasiado largo, vencido el plazo o EOF) se cierra sin responder.
    if BufReader::new(read_half.take(MAX_LINE)).read_line(&mut line).unwrap_or(0) == 0
        || !line.ends_with('\n')
    {
        return;
    }
    let reply = |w: &mut TcpStream, v: &serde_json::Value| {
        let _ = writeln!(w, "{v}");
        let _ = w.flush();
    };
    let env: Envelope = match serde_json::from_str(line.trim()) {
        Ok(e) => e,
        Err(_) => {
            // Un pedido ilegible puede ser un token malo con otra forma: no se distingue.
            reply(&mut writer, &err("pedido inválido"));
            return;
        }
    };
    if env.token != token {
        reply(&mut writer, &err("token inválido"));
        return;
    }
    let (rtx, rrx) = mpsc::channel();
    if tx.send(Incoming { req: env.req, reply: rtx }).is_err() {
        return;
    }
    if let Some(ctx) = &ctx {
        ctx.request_repaint();
    }
    if let Ok(resp) = rrx.recv_timeout(REPLY_TIMEOUT) {
        reply(&mut writer, &resp);
    }
}

impl ControlServer {
    /// Borra el archivo de instancia; `control.json` solo si apunta a este proceso.
    pub fn shutdown(&self) {
        let _ = std::fs::remove_file(&self.instance);
        if let Ok(s) = std::fs::read_to_string(&self.latest) {
            if let Ok(info) = serde_json::from_str::<ControlInfo>(&s) {
                if info.pid == self.pid {
                    let _ = std::fs::remove_file(&self.latest);
                }
            }
        }
    }
}

#[cfg(test)]
pub fn test_dir() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "void-rift-test-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        nanos
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::client::send;
    use crate::control::proto::ok;
    use serde_json::json;

    #[test]
    fn server_roundtrip_and_token_check() {
        let dir = test_dir();
        let srv = start_at(&dir, None).unwrap();
        let info_path = dir.join(format!("control-{}.json", std::process::id()));
        let info: ControlInfo =
            serde_json::from_str(&std::fs::read_to_string(&info_path).unwrap()).unwrap();

        let rx = srv.rx;
        let worker = std::thread::spawn(move || {
            let inc = rx.recv().unwrap();
            assert_eq!(inc.req, Request::List);
            inc.reply.send(ok(json!({"echo": "list"}))).unwrap();
            rx
        });
        let resp = send(&info_path, &Request::List).unwrap();
        assert_eq!(resp, json!({"ok": true, "echo": "list"}));
        let rx = worker.join().unwrap();

        let mut s = TcpStream::connect(("127.0.0.1", info.port)).unwrap();
        writeln!(s, "{}", json!({"token": "malo", "cmd": "list"})).unwrap();
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["error"], "token inválido");
        assert!(rx.try_recv().is_err());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&info_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let srv = ControlServer {
            rx,
            instance: info_path.clone(),
            latest: dir.join("control.json"),
            pid: std::process::id(),
        };
        srv.shutdown();
        assert!(!info_path.exists());
        assert!(!dir.join("control.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlong_unauthenticated_line_is_closed() {
        let dir = test_dir();
        let srv = start_at(&dir, None).unwrap();
        let info_path = dir.join("control.json");
        let info: ControlInfo =
            serde_json::from_str(&std::fs::read_to_string(&info_path).unwrap()).unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", info.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let chunk = vec![b'a'; 64 * 1024];
        for _ in 0..(MAX_LINE as usize / chunk.len() + 2) {
            if s.write_all(&chunk).is_err() {
                break;
            }
        }
        let mut buf = [0u8; 16];
        match s.read(&mut buf) {
            Ok(n) => assert_eq!(n, 0),
            Err(e) => assert_ne!(e.kind(), std::io::ErrorKind::WouldBlock),
        }
        assert!(srv.rx.try_recv().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shutdown_keeps_latest_of_other_pid() {
        let dir = test_dir();
        let srv = start_at(&dir, None).unwrap();
        let other = ControlInfo { port: 1, token: "x".into(), pid: std::process::id() + 1 };
        std::fs::write(dir.join("control.json"), serde_json::to_vec(&other).unwrap()).unwrap();
        srv.shutdown();
        assert!(dir.join("control.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_is_64_hex_and_varies() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
