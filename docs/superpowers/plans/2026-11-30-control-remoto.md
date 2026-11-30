# Control remoto de Promsole: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que `promsole ctl …`, ejecutado desde una terminal de Promsole (por ejemplo por Claude Code), abra pestañas, ejecute comandos, liste, lea y cierre pestañas de la instancia que está corriendo, con confirmación del usuario dentro de Promsole para todo lo que ejecuta o mata procesos.

**Architecture:** La app abre un `TcpListener` en `127.0.0.1:0` con token y lo publica en `control-<pid>.json`. Un hilo recibe peticiones JSON de una línea y las pasa por `mpsc` al hilo de la UI, que las ejecuta en `App::logic()` o las encola para aprobación en un cuadro modal. El mismo binario, con `ctl` como primer argumento, actúa de cliente sin abrir ventana.

**Tech Stack:** Rust 2024, egui/eframe 0.37, `serde`/`serde_json` (ya presentes), `std::net`, `std::sync::mpsc`. Sin crates nuevos.

**Spec:** `docs/superpowers/specs/2026-11-30-control-remoto-design.md`

## Global Constraints

- Sin dependencias nuevas en `Cargo.toml`.
- Sin commits: el usuario no quiere commits salvo que los pida. Los pasos de cierre de cada tarea son de verificación, no de commit.
- `cargo` está en `~/.cargo/bin/cargo` (puede no estar en el `PATH` del agente).
- Toda la interfaz y los mensajes de error en español latinoamericano; identificadores en inglés como el resto del código.
- Solo loopback (`127.0.0.1`); toda petición lleva `token`; archivo de control con permisos `0600` en Unix.
- Variables de entorno exactas: `PROMSOLE_CLI` (ruta de `current_exe()`), `PROMSOLE_CONTROL` (ruta de `control-<pid>.json`).
- Archivos: `data_dir()/control-<pid>.json` por instancia y `data_dir()/control.json` apuntando a la última; `data_dir()` es `crate::shell::data_dir()`.
- Límites: espera de 5 s para pedidos sin confirmación, 120 s para los que la necesitan; `read` por defecto 40 líneas, máximo 500.
- Códigos de salida del cliente: 0 ok, 1 error, 2 `"rechazado"`, 3 `"sin respuesta"`.
- `ctl tab` no cambia la pestaña activa salvo con `--focus`.
- No existe "permitir siempre".

## Review Focus

1. `--cwd` con `~`, ruta relativa o espacios (`~/Development/Gustavo Pezzini/…`): el cliente la expande a absoluta antes de enviarla → test `resolve_cwd_*` en la Tarea 1.
2. Comandos con `&&`, comillas, acentos y espacios llegan intactos al shell → test `request_roundtrip_preserves_command` en la Tarea 1.
3. App cerrada o `control.json` viejo: el cliente falla rápido con "Promsole no está abierto" y código 1, sin colgarse → test `client_reports_closed_app` en la Tarea 4.
4. La app se cierra o descarta el pedido mientras el cliente espera: EOF → "sin respuesta" y código 3 → test `client_maps_eof_to_no_answer` en la Tarea 4.
5. La pestaña indicada ya no existe (el usuario la cerró entre `list` y `run`, o mientras esperaba la aprobación): error "No existe la pestaña <id>" y nada se ejecuta → verificación manual 5 de la Tarea 7 (depende de `App`, que no tiene tests).

---

### Task 1: Protocolo y parseo de argumentos

**Files:**
- Create: `src/control/mod.rs` (declara `pub mod proto; pub mod approval; pub mod server; pub mod client;`)
- Create: `src/control/proto.rs`
- Modify: `src/main.rs` (agregar `mod control;`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
  #[serde(tag = "cmd", rename_all = "snake_case")]
  pub enum Request {
      Tab { cwd: String, run: Option<String>, title: Option<String>, workspace: Option<String>, focus: bool },
      Run { tab: u64, command: String },
      List,
      Read { tab: u64, lines: usize },
      Close { tab: u64 },
  }
  #[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
  pub struct Envelope { pub token: String, #[serde(flatten)] pub req: Request }
  pub enum CtlCommand { Send(Request), InstallSkill }
  pub fn parse_args(args: &[String], cwd: &Path, home: &Path) -> Result<CtlCommand, String>
  pub fn resolve_cwd(raw: &str, cwd: &Path, home: &Path) -> PathBuf
  pub fn ok(data: serde_json::Value) -> serde_json::Value   // agrega "ok": true a un objeto
  pub fn err(msg: &str) -> serde_json::Value                 // {"ok":false,"error":msg}
  pub const DEFAULT_LINES: usize = 40; pub const MAX_LINES: usize = 500;
  ```
  `args` es lo que viene después de `ctl` (sin `ctl`).

- [ ] **Step 1: Escribir los tests en `src/control/proto.rs` (`#[cfg(test)]`)**

  ```rust
  fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }
  let home = Path::new("/Users/u"); let here = Path::new("/Users/u/work");

  // tab_parses_all_flags
  assert_eq!(parse_args(&s(&["tab","--cwd","~/a b","--run","pnpm build:ce && pnpm preview:ce","--title","mfe","--workspace","nav","--focus"]), here, home).unwrap(),
      CtlCommand::Send(Request::Tab { cwd: "/Users/u/a b".into(), run: Some("pnpm build:ce && pnpm preview:ce".into()), title: Some("mfe".into()), workspace: Some("nav".into()), focus: true }));
  // tab_requires_cwd
  assert!(parse_args(&s(&["tab"]), here, home).is_err());
  // run_joins_remaining_args
  assert_eq!(parse_args(&s(&["run","--tab","7","npm","run","dev"]), here, home).unwrap(), CtlCommand::Send(Request::Run { tab: 7, command: "npm run dev".into() }));
  // read_defaults_and_caps_lines
  assert_eq!(parse_args(&s(&["read","--tab","3"]), here, home).unwrap(), CtlCommand::Send(Request::Read { tab: 3, lines: 40 }));
  assert_eq!(parse_args(&s(&["read","--tab","3","--lines","9999"]), here, home).unwrap(), CtlCommand::Send(Request::Read { tab: 3, lines: 500 }));
  // list_close_install
  assert_eq!(parse_args(&s(&["list"]), here, home).unwrap(), CtlCommand::Send(Request::List));
  assert_eq!(parse_args(&s(&["close","--tab","2"]), here, home).unwrap(), CtlCommand::Send(Request::Close { tab: 2 }));
  assert!(matches!(parse_args(&s(&["install-skill"]), here, home).unwrap(), CtlCommand::InstallSkill));
  // unknown_subcommand_and_bad_id
  assert!(parse_args(&s(&["bogus"]), here, home).is_err());
  assert!(parse_args(&s(&["close","--tab","x"]), here, home).is_err());
  // resolve_cwd_tilde_relative_absolute
  assert_eq!(resolve_cwd("~", here, home), PathBuf::from("/Users/u"));
  assert_eq!(resolve_cwd("../mfe/x", here, home), PathBuf::from("/Users/u/work/../mfe/x"));
  assert_eq!(resolve_cwd("/opt/a", here, home), PathBuf::from("/opt/a"));
  // request_roundtrip_preserves_command
  let e = Envelope { token: "t".into(), req: Request::Run { tab: 1, command: "echo \"ñandú\" && ls 'a b'".into() } };
  let line = serde_json::to_string(&e).unwrap();
  assert!(!line.contains('\n'));
  assert_eq!(serde_json::from_str::<Envelope>(&line).unwrap(), e);
  // ok_and_err_shapes
  assert_eq!(ok(serde_json::json!({"tab":4})), serde_json::json!({"ok":true,"tab":4}));
  assert_eq!(err("rechazado"), serde_json::json!({"ok":false,"error":"rechazado"}));
  ```
  `CtlCommand` necesita `#[derive(Debug, PartialEq)]` para los `assert_eq!`.

- [ ] **Step 2: Correr y ver que fallen**

  Run: `~/.cargo/bin/cargo test control::proto`
  Expected: error de compilación (tipos sin definir).

- [ ] **Step 3: Implementar `proto.rs`**

  `resolve_cwd`: `~` y `~/…` → `home`; relativa → `cwd.join(raw)` (sin canonicalizar: la app valida que exista); absoluta tal cual. Los mensajes de error de `parse_args` en español y con el uso correcto, p. ej. `"uso: promsole ctl tab --cwd <carpeta> [--run <comando>] [--title <nombre>] [--workspace <nombre>] [--focus]"`.

- [ ] **Step 4: Correr y ver que pasen**

  Run: `~/.cargo/bin/cargo test control::proto`
  Expected: PASS.

---

### Task 2: Cola de aprobación (lógica pura)

**Files:**
- Create: `src/control/approval.rs`

**Interfaces:**
- Consumes: `Request` (Task 1).
- Produces:
  ```rust
  pub fn needs_confirmation(req: &Request, tab_running: bool) -> bool
  pub struct Summary { pub action: String, pub command: String, pub cwd: String }
  pub struct Pending { pub req: Request, pub summary: Summary, pub reply: std::sync::mpsc::Sender<serde_json::Value>, pub since: std::time::Instant }
  #[derive(Default)] pub struct ApprovalQueue { /* VecDeque<Pending> */ }
  impl ApprovalQueue {
      pub fn push(&mut self, p: Pending);
      pub fn current(&self) -> Option<&Pending>;
      pub fn len(&self) -> usize;
      pub fn is_empty(&self) -> bool;
      pub fn take_current(&mut self) -> Option<Pending>;
      pub fn take_all(&mut self) -> Vec<Pending>;              // en orden de llegada
      pub fn take_expired(&mut self, now: Instant, max: Duration) -> Vec<Pending>;
  }
  pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);
  ```
  Textos exactos de `Summary.action`: `"Ejecutar"` (Tab con `run` y Run) y `"Cerrar la pestaña"` (Close).

- [ ] **Step 1: Tests**

  ```rust
  // needs_confirmation_rules
  assert!(needs_confirmation(&Request::Tab{cwd:"/a".into(),run:Some("ls".into()),title:None,workspace:None,focus:false}, false));
  assert!(!needs_confirmation(&Request::Tab{cwd:"/a".into(),run:None,title:None,workspace:None,focus:false}, false));
  assert!(needs_confirmation(&Request::Run{tab:1,command:"ls".into()}, false));
  assert!(needs_confirmation(&Request::Close{tab:1}, true));
  assert!(!needs_confirmation(&Request::Close{tab:1}, false));
  assert!(!needs_confirmation(&Request::List, false));
  assert!(!needs_confirmation(&Request::Read{tab:1,lines:40}, true));
  // queue_order_and_take_all_only_takes_queued
  //   push A, B → take_current() == A; push C; take_all() == [B, C]; is_empty()
  // take_expired_removes_only_old
  //   push A (since = now - 121 s), B (since = now) → take_expired(now, APPROVAL_TIMEOUT) == [A]; len() == 1
  ```
  Para construir `Pending` en los tests, usar un `mpsc::channel()` y comparar por `req`.

- [ ] **Step 2: Correr y ver que fallen** — `~/.cargo/bin/cargo test control::approval` → error de compilación.
- [ ] **Step 3: Implementar `approval.rs`** con un `VecDeque<Pending>`.
- [ ] **Step 4: Correr y ver que pasen** — mismo comando → PASS.

---

### Task 3: Workspaces por nombre (lógica pura)

**Files:**
- Modify: `src/workspaces.rs` (función nueva + tests en el `mod tests` existente)

**Interfaces:**
- Consumes: `group`, `find_workspace` (ya existen en `src/workspaces.rs`).
- Produces:
  ```rust
  pub fn attach_named(
      tab_ids: &[u64], workspaces: &[Workspace],
      pending: &mut std::collections::HashMap<String, u64>,
      name: &str, new_id: u64,
  ) -> Vec<Workspace>
  ```
  Reglas (spec, "Workspaces por nombre"):
  - existe un workspace con `name` → agrega `new_id` al final de sus `tabs` **sin** cambiar `active`;
  - si no, y `pending[name]` es una pestaña que sigue en `tab_ids` y está suelta → `group(tab_ids, workspaces, new_id, first)` (crea `[first, new_id]`), asigna `name` a ese workspace y quita `name` de `pending`;
  - si no → `pending.insert(name, new_id)` y devuelve los workspaces sin cambios.

- [ ] **Step 1: Tests** (con el helper `ws(id, tabs)` que ya existe en el módulo)

  ```rust
  // attach_named_first_tab_waits_second_creates
  let mut p = HashMap::new();
  let w = attach_named(&[1,2,3], &[], &mut p, "nav", 2);
  assert!(w.is_empty()); assert_eq!(p.get("nav"), Some(&2));
  let w = attach_named(&[1,2,3], &w, &mut p, "nav", 3);
  assert_eq!(w.len(), 1); assert_eq!(w[0].name, "nav"); assert_eq!(w[0].tabs, vec![2,3]); assert!(p.is_empty());
  // attach_named_existing_appends_without_activating
  let mut base = ws(1, &[5,6]); base.name = "nav".into(); base.active = 0;
  let w = attach_named(&[5,6,7], &[base], &mut HashMap::new(), "nav", 7);
  assert_eq!(w[0].tabs, vec![5,6,7]); assert_eq!(w[0].active, 0);
  // attach_named_pending_tab_closed_starts_over
  let mut p = HashMap::from([("nav".to_string(), 9)]);
  let w = attach_named(&[1,2], &[], &mut p, "nav", 2);
  assert!(w.is_empty()); assert_eq!(p.get("nav"), Some(&2));
  ```

- [ ] **Step 2: Correr y ver que fallen** — `~/.cargo/bin/cargo test workspaces` → error de compilación.
- [ ] **Step 3: Implementar `attach_named`.**
- [ ] **Step 4: Correr y ver que pasen** — mismo comando → PASS (incluidos los tests existentes).

---

### Task 4: Servidor y cliente de red

**Files:**
- Create: `src/control/server.rs`
- Create: `src/control/client.rs`

**Interfaces:**
- Consumes: `Envelope`, `Request`, `CtlCommand`, `parse_args`, `ok`, `err` (Task 1); `crate::shell::data_dir()`.
- Produces:
  ```rust
  // server.rs
  pub struct Incoming { pub req: Request, pub reply: std::sync::mpsc::Sender<serde_json::Value> }
  pub struct ControlServer { pub rx: std::sync::mpsc::Receiver<Incoming>, /* rutas de archivos, token */ }
  #[derive(Serialize, Deserialize)] pub struct ControlInfo { pub port: u16, pub token: String, pub pid: u32 }
  pub fn instance_file() -> PathBuf        // data_dir()/control-<pid>.json
  pub fn latest_file() -> PathBuf          // data_dir()/control.json
  pub fn new_token() -> String             // 64 caracteres hex
  pub fn start(ctx: egui::Context) -> std::io::Result<ControlServer>
  pub fn start_at(dir: &Path, ctx: Option<egui::Context>) -> std::io::Result<ControlServer>  // para tests
  impl ControlServer { pub fn shutdown(&self); }  // borra el archivo de instancia; borra control.json solo si su pid es el propio
  // client.rs
  pub fn run_cli(args: &[String]) -> i32
  pub fn send(info_path: &Path, req: &Request) -> Result<serde_json::Value, (i32, String)>
  pub fn exit_code_for(resp: &serde_json::Value) -> i32
  pub const SKILL: &str = include_str!("../../skills/promsole/SKILL.md");
  ```

  Comportamiento:
  - `start_at`: `TcpListener::bind("127.0.0.1:0")`, escribe `ControlInfo` en ambos archivos (en Unix, `OpenOptionsExt::mode(0o600)`), y lanza un hilo que acepta conexiones; cada conexión en su propio hilo: lee una línea, valida el token (inválido → responde `err("token inválido")` y cierra), envía `Incoming` por el canal, llama `ctx.request_repaint()` si hay `ctx`, espera la respuesta con `recv_timeout(130 s)`, la escribe con `\n` y cierra. Si el `Sender` de respuesta se descarta, cierra sin escribir.
  - `new_token`: en Unix 32 bytes de `/dev/urandom`; si falla o en Windows, mezclar `RandomState::new().build_hasher()` con tiempo y pid varias veces hasta tener 32 bytes.
  - `send`: ruta de info desde `PROMSOLE_CONTROL` o `latest_file()`; archivo ausente o conexión rechazada → `Err((1, "Promsole no está abierto"))`; timeout de lectura de 130 s; EOF sin línea → `Err((3, "sin respuesta"))`.
  - `exit_code_for`: `ok:true` → 0; `error == "rechazado"` → 2; `error == "sin respuesta"` → 3; otro → 1.
  - `run_cli`: parsea con `parse_args(args, current_dir, home_dir)`; `InstallSkill` escribe `SKILL` en `~/.claude/skills/promsole/SKILL.md` (crea carpetas) e imprime la ruta; si no, imprime la respuesta JSON en una línea en stdout (si es error, también el mensaje en stderr) y devuelve el código.

- [ ] **Step 1: Crear `skills/promsole/SKILL.md` provisional** (una línea; el contenido real va en la Task 7) para que compile `include_str!`.

- [ ] **Step 2: Tests**

  ```rust
  // server_roundtrip_and_token_check (server.rs)
  //   dir temporal (std::env::temp_dir().join(format!("promsole-test-{}", nanos)));
  //   let srv = start_at(&dir, None)?; leer ControlInfo de dir/control-<pid>.json;
  //   hilo que hace `srv.rx.recv()` y responde ok(json!({"echo": "list"}));
  //   send(&info_path, &Request::List) == Ok(json!({"ok":true,"echo":"list"}))
  //   conexión manual con token "malo" → respuesta con "error":"token inválido"
  //   #[cfg(unix)] permisos del archivo == 0o600
  //   srv.shutdown() → el archivo de instancia ya no existe
  // client_reports_closed_app (client.rs)
  //   bind a 127.0.0.1:0, anotar el puerto, soltar el listener; escribir ControlInfo con ese puerto;
  //   send(...) == Err((1, "Promsole no está abierto".into())) en menos de 2 s
  // client_maps_eof_to_no_answer
  //   start_at; hilo que recibe el Incoming y lo descarta (drop del reply);
  //   send(...) == Err((3, "sin respuesta".into()))
  // exit_codes
  //   exit_code_for(&json!({"ok":true})) == 0; {"ok":false,"error":"rechazado"} == 2;
  //   {"ok":false,"error":"sin respuesta"} == 3; {"ok":false,"error":"x"} == 1
  // token_is_64_hex_and_varies
  ```
  `start_at` recibe el directorio para que los tests no toquen `data_dir()`; `send` recibe la ruta del archivo de info por la misma razón.

- [ ] **Step 3: Correr y ver que fallen** — `~/.cargo/bin/cargo test control::` → error de compilación.
- [ ] **Step 4: Implementar `server.rs` y `client.rs`.**
- [ ] **Step 5: Correr y ver que pasen** — `~/.cargo/bin/cargo test control::` → PASS.

---

### Task 5: Integración en la app (ejecutar pedidos)

**Files:**
- Modify: `src/app.rs` (campos de `App`, `App::new`, `logic()`, `on_exit`, cierre de ventana, métodos nuevos)
- Modify: `src/shell.rs:229` (`Shell::spawn`: variables de entorno)

**Interfaces:**
- Consumes: `server::{start, Incoming, ControlServer}`, `approval::{ApprovalQueue, Pending, Summary, needs_confirmation, APPROVAL_TIMEOUT}`, `workspaces::attach_named`, `proto::{ok, err}`.
- Produces (para la Task 6):
  ```rust
  // campos nuevos de App
  pub control: Option<crate::control::server::ControlServer>,
  pub approvals: crate::control::approval::ApprovalQueue,
  pending_workspaces: HashMap<String, u64>,
  // métodos
  pub fn approve_current(&mut self, ctx: &egui::Context);
  pub fn reject_current(&mut self);
  pub fn approve_all(&mut self, ctx: &egui::Context);
  fn handle_control(&mut self, ctx: &egui::Context);                       // se llama en logic()
  fn execute_control(&mut self, req: Request, ctx: &egui::Context) -> serde_json::Value;
  pub fn spawn_tab(&mut self, ctx: &egui::Context, cwd: PathBuf, activate: bool) -> u64;
  ```

  Comportamiento:
  - `App::new`: `control = server::start(cc.egui_ctx.clone()).ok()` salvo en modo `readonly`/captura (no abrir el servidor en capturas). Si falla, la app sigue sin control.
  - `Shell::spawn`: `cmd.env("PROMSOLE_CLI", current_exe)` y `cmd.env("PROMSOLE_CONTROL", server::instance_file())`.
  - `handle_control`: drena `rx` con `try_recv`. Por cada `Incoming`: calcula `tab_running` (si la pestaña existe y su panel enfocado `is_running()`); si `needs_confirmation`, arma `Summary` (`command` = comando a ejecutar o el que está corriendo; `cwd` = carpeta pedida o la del panel) y hace `approvals.push`; si la ventana no tiene foco, `ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational)`. Si no necesita confirmación, responde enseguida con `execute_control`. Después, `take_expired(now, APPROVAL_TIMEOUT)` responde `err("sin respuesta")` a cada uno.
  - `approve_current` / `approve_all`: ejecutan con `execute_control` y responden; `reject_current`: responde `err("rechazado")`.
  - `execute_control`:
    - `Tab`: la carpeta debe ser un directorio → si no, `err("La carpeta no existe: <ruta>")`. `spawn_tab(ctx, cwd, focus)`; `custom_title = title`; si hay `workspace`, `self.workspaces = attach_named(&ids, &self.workspaces, &mut self.pending_workspaces, name, id)`; si hay `run`, `record_history(pid, cmd)` y `pane.run(cmd)`. Responde `ok(json!({"tab": id}))`.
    - `Run`: pestaña inexistente → `err("No existe la pestaña <id>")`; panel con comando corriendo → `err("La pestaña <id> ya está ejecutando: <comando>")`; si no, `record_history` + `run`. Se revalida al aprobar (la pestaña pudo cerrarse mientras se esperaba).
    - `List`: por pestaña `{"id","title": tab_title(tab),"cwd","workspace": nombre o null,"running": comando o null,"last_exit": exit_code del último bloque o null}`.
    - `Read`: panel enfocado; si `running`, `command` del bloque en curso, `"running": true`, `"exit": null` y la salida de `shell.stream.current`; si no, el último de `blocks` con su `exit_code`; sin bloques → `"command": null`. `output` = últimas `lines` líneas de `plain_text()`.
    - `Close`: `close_tab(index, ctx)` y quitar el id de `pending_workspaces`. Como `close_tab` cambia `active`, guardar el id de la pestaña activa antes y restaurar `active` por id después (cerrar por control no debe mover al usuario).
    - Toda acción que cambia algo marca `dirty`.
  - `spawn_tab`: crea el panel con `new_pane(ctx, Some(cwd))`, inserta el `Tab` al final de `tabs`, y solo si `activate` pone `active` y `focus_input` (si la pestaña pertenece a un workspace, además ajusta su `active`). Devuelve el `Tab.id`.
  - Salida: en `on_exit` y en el camino de `close_requested` que ya guarda la sesión, `control.shutdown()` y responder `err("sin respuesta")` a todo lo pendiente.

- [ ] **Step 1: Implementar lo anterior.**
- [ ] **Step 2: Compilar y correr todos los tests** — `~/.cargo/bin/cargo build && ~/.cargo/bin/cargo test` → sin errores ni warnings nuevos; PASS.
- [ ] **Step 3: Prueba rápida sin cuadro** (los pedidos sin confirmación ya funcionan): abrir la app con `~/.cargo/bin/cargo run`, y en una pestaña: `"$PROMSOLE_CLI" ctl tab --cwd ~ --workspace prueba` dos veces → dos pestañas nuevas agrupadas en "prueba", la activa no cambia; `"$PROMSOLE_CLI" ctl list` las muestra.

---

### Task 6: Cuadro de confirmación

**Files:**
- Create: `src/approval_ui.rs` (y `mod approval_ui;` en `src/main.rs`)
- Modify: `src/app.rs` (llamar `crate::approval_ui::show(self, &ctx)` justo después de `crate::overlays::show(self, &ctx)`, en `app.rs:1390`)

**Interfaces:**
- Consumes: `App::{approvals, approve_current, reject_current, approve_all}` (Task 5); `widgets::{float_panel, float_frame_ex, FLOAT_PAD, FLOAT_PAD_TOP}` y el patrón de `rename()` en `src/overlays.rs:646`.
- Produces: `pub fn show(app: &mut App, ctx: &egui::Context)`.

  Comportamiento y textos exactos:
  - No dibuja nada si `approvals.is_empty()`.
  - Fondo que bloquea clics (como `backdrop` en `overlays.rs`, sin cerrar al hacer clic fuera) y `egui::Area` en `Order::Foreground` por encima de cualquier otro overlay.
  - Título incrustado en el borde: `"Control remoto"`; a la derecha, si `len() > 1`: `"1 de N"`.
  - Primera línea: `"Ejecutar"` o `"Cerrar la pestaña (está corriendo"` + comando + `")"`, según `Summary.action`.
  - Línea de carpeta: `"en "` + `cwd` acortada con `~`.
  - Comando completo en fuente monoespaciada, con ajuste de línea (sin truncar).
  - Botones: `"Permitir"` (Enter), `"Rechazar"` (Esc) y, si `len() > 1`, `"Permitir los N"`.
  - Enter y Esc se consumen con `ctx.input_mut(|i| i.consume_key(...))` antes que el resto de la UI, para que no lleguen a la línea de comandos.

- [ ] **Step 1: Implementar `approval_ui.rs` y la llamada en `app.rs`.**
- [ ] **Step 2: Compilar** — `~/.cargo/bin/cargo build` → sin errores.
- [ ] **Step 3: Verificar visualmente**: con la app abierta, desde una pestaña lanzar en segundo plano tres `"$PROMSOLE_CLI" ctl tab --cwd ~ --run "echo $i" --workspace prueba &` → aparece el cuadro con "1 de 3" y "Permitir los 3"; Esc rechaza el primero (su cliente sale con código 2 y no se crea la pestaña); "Permitir los 2" crea las otras dos. Captura de pantalla para revisión.

---

### Task 7: Modo cliente, skill y documentación

**Files:**
- Modify: `src/main.rs` (rama `ctl` al inicio de `main`)
- Modify: `skills/promsole/SKILL.md` (contenido real)
- Modify: `README.md` (sección nueva)

**Interfaces:**
- Consumes: `client::run_cli` (Task 4).

  - `main.rs`: al principio de `main`, si `args.get(1).map(String::as_str) == Some("ctl")`, en Windows llamar `AttachConsole(u32::MAX)` declarada con `#[link(name = "kernel32")] unsafe extern "system" { fn AttachConsole(pid: u32) -> i32; }`, y luego `std::process::exit(control::client::run_cli(&args[2..]))`. No se crea ventana.
  - `SKILL.md`: frontmatter `name: promsole` y una `description` que la active cuando el usuario pida abrir terminales o pestañas, levantar servidores o preparar un workspace (de VS Code o de carpetas) en Promsole. El cuerpo cubre lo que pide la spec en "Skill para Claude Code": comprobar `$PROMSOLE_CLI`; usar siempre `"$PROMSOLE_CLI" ctl …`; los seis comandos con un ejemplo cada uno; la receta de 4 pasos (leer `.code-workspace` y resolver rutas relativas a su carpeta, `ctl list` y reutilizar pestañas, una pestaña por carpeta con comandos encadenados con `&&`, `ctl read` para confirmar); avisar al usuario que debe aprobar en Promsole; ante `rechazado` no reintentar y preguntar; no inventar comandos que el usuario no dio; y la nota de que el sandbox de Claude Code puede bloquear la conexión local.
  - `README.md`: sección "Controlar Promsole desde Claude Code" con `promsole ctl install-skill` (usando la ruta del binario dentro de `Promsole.app`), un ejemplo de pedido, la explicación del cuadro de confirmación y la advertencia de no aprobar `ctl` de forma permanente en Claude Code.

- [ ] **Step 1: Implementar.**
- [ ] **Step 2: Compilar y tests** — `~/.cargo/bin/cargo build && ~/.cargo/bin/cargo test` → PASS.
- [ ] **Step 3: Verificaciones manuales** (con la app abierta mediante `~/.cargo/bin/cargo run`, desde una de sus pestañas):
  1. `"$PROMSOLE_CLI" ctl list` imprime JSON y no abre otra ventana.
  2. `"$PROMSOLE_CLI" ctl tab --cwd ~/no-existe` → error "La carpeta no existe…", código 1.
  3. `"$PROMSOLE_CLI" ctl tab --cwd . --run "ls" --title prueba` → cuadro; al permitir, la pestaña "prueba" ejecuta `ls`; `ctl read --tab <id>` devuelve su salida y `"exit": 0`.
  4. `ctl run` en una pestaña con `sleep 30` corriendo → error "ya está ejecutando".
  5. `ctl run --tab <id>` → mientras el cuadro espera, cerrar esa pestaña con el mouse y luego permitir → error "No existe la pestaña <id>", nada se ejecuta.
  6. `ctl close` de una pestaña con `sleep 30` → cuadro "Cerrar la pestaña (está corriendo sleep 30)"; la pestaña activa no cambia.
  7. Fuera de Promsole (otra terminal, con la app cerrada): `target/debug/promsole ctl list` → "Promsole no está abierto", código 1.
  8. `"$PROMSOLE_CLI" ctl install-skill` crea `~/.claude/skills/promsole/SKILL.md`.
- [ ] **Step 4: Prueba de punta a punta**: en una pestaña de Promsole abrir `claude` y pedirle el escenario de `~/Development/acme/workspace/nav.code-workspace` (frontend con `npm run dev`, los mfe con `pnpm build:ce && pnpm preview:ce`). Esperado: un cuadro con "1 de 3", tres pestañas en el workspace "nav" ejecutando sus comandos, el usuario sigue en la pestaña de Claude, y Claude informa el estado leído con `ctl read`.
