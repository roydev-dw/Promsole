#[derive(Clone, Debug, PartialEq)]
pub struct CommandCompletion {
    pub command: String,
    pub exit_code: i32,
    pub elapsed_secs: f64,
    pub used_alt_screen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationContent {
    pub title: String,
    pub body: String,
    pub sound: &'static str,
}

const MAX_COMMAND_CHARS: usize = 80;
const SUCCESS_SOUND: &str = "Glass";
const FAILURE_SOUND: &str = "Basso";
const NEEDS_YOU_SOUND: &str = "Ping";
const NOTIFICATION_SCRIPT: [&str; 3] = [
    "on run argv",
    "display notification (item 1 of argv) with title (item 2 of argv) sound name (item 3 of argv)",
    "end run",
];

pub fn should_notify(
    enabled: bool,
    min_secs: f32,
    ignore: &[String],
    completion: &CommandCompletion,
) -> bool {
    enabled
        && !completion.used_alt_screen
        && !completion.command.trim().is_empty()
        && completion.elapsed_secs >= f64::from(min_secs)
        && !command_is_ignored(&completion.command, ignore)
}

/// Un comando es trivial sólo si lo es cada una de sus partes: con `&&`,
/// `||`, `;` o `|` queremos avisar si algún segmento hace trabajo real.
fn command_is_ignored(command: &str, ignore: &[String]) -> bool {
    let first_line = command.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    first_line
        .replace("&&", ";")
        .split(|c| matches!(c, '|' | ';'))
        .filter(|segment| !segment.trim().is_empty())
        .all(|segment| {
            command_name(segment).is_some_and(|name| {
                ignore
                    .iter()
                    .any(|ignored| ignored.trim().eq_ignore_ascii_case(name.as_str()))
            })
        })
}

/// Convierte el texto del ajuste (separado por comas) en lista: sin espacios,
/// sin vacíos y sin duplicados (sin distinguir mayúsculas).
pub fn parse_ignore_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in text.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(item)) {
            out.push(item.to_string());
        }
    }
    out
}

/// Nombre real del programa: ignora asignaciones de entorno (`FOO=bar`) y
/// envolturas (`sudo`, `env`, …), quita `\` y la ruta, descarta las
/// extensiones de Windows y deja todo en minúsculas.
pub fn command_name(command: &str) -> Option<String> {
    let line = command.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    for token in line.split_whitespace() {
        if is_env_assignment(token) {
            continue;
        }
        let name = executable_name(token)?;
        if WRAPPERS.contains(&name.as_str()) {
            continue;
        }
        return Some(name);
    }
    None
}

const WRAPPERS: &[&str] = &["sudo", "time", "command", "builtin", "nocorrect", "noglob", "env"];

fn is_env_assignment(token: &str) -> bool {
    token.split_once('=').is_some_and(|(name, _)| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn executable_name(token: &str) -> Option<String> {
    let unescaped = token.strip_prefix('\\').unwrap_or(token);
    let base = unescaped.rsplit(['/', '\\']).next()?.to_lowercase();
    let trimmed = [".exe", ".cmd", ".bat", ".ps1"]
        .iter()
        .fold(base.as_str(), |base, ext| base.strip_suffix(ext).unwrap_or(base));
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn notification_content(completion: &CommandCompletion, place: Option<&str>) -> NotificationContent {
    let succeeded = completion.exit_code == 0;
    let summary = command_summary(&completion.command);
    let duration = crate::pane_ui::fmt_duration(completion.elapsed_secs);
    let place = place.map(str::trim).filter(|p| !p.is_empty());
    let (title, body) = if succeeded {
        let body = match place {
            Some(place) => format!("En {place} · tardó {duration}"),
            None => format!("Tardó {duration}"),
        };
        (format!("✓ Terminó: {summary}"), body)
    } else {
        let body = match place {
            Some(place) => format!("Salida {} · en {place} · tardó {duration}", completion.exit_code),
            None => format!("Salida {} · tardó {duration}", completion.exit_code),
        };
        (format!("✗ Falló: {summary}"), body)
    };
    NotificationContent { title, body, sound: if succeeded { SUCCESS_SOUND } else { FAILURE_SOUND } }
}

/// Aviso de que Claude espera al usuario en una pestaña.
pub fn needs_you_content(tab: &str, workspace: Option<&str>) -> NotificationContent {
    let tab = tab.trim();
    let body = match workspace.map(str::trim).filter(|w| !w.is_empty() && *w != tab) {
        Some(w) => format!("{tab} · {w}"),
        None => tab.to_string(),
    };
    NotificationContent { title: "Claude te necesita".to_string(), body, sound: NEEDS_YOU_SOUND }
}

fn command_summary(command: &str) -> String {
    let trimmed = command.trim();
    let mut lines = trimmed.lines();
    let first_line = lines.next().unwrap_or_default();
    if first_line.chars().count() > MAX_COMMAND_CHARS {
        let head: String = first_line.chars().take(MAX_COMMAND_CHARS).collect();
        return format!("{head}…");
    }
    if lines.next().is_some() {
        return format!("{first_line} …");
    }
    first_line.to_string()
}

pub fn osascript_args(content: &NotificationContent) -> Vec<String> {
    let mut args: Vec<String> = NOTIFICATION_SCRIPT
        .iter()
        .flat_map(|line| ["-e".to_string(), (*line).to_string()])
        .collect();
    args.push("--".to_string());
    args.extend([content.body.clone(), content.title.clone(), content.sound.to_string()]);
    args
}

#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "macos")]
use std::sync::{mpsc, Once};
#[cfg(target_os = "macos")]
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
use block2::{DynBlock, RcBlock};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
#[cfg(target_os = "macos")]
use objc2::{define_class, msg_send, AnyThread};
#[cfg(target_os = "macos")]
use objc2_app_kit::NSSound;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSError, NSBundle, NSString};
#[cfg(target_os = "macos")]
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

#[cfg(target_os = "macos")]
define_class!(
    // Sin este delegado macOS no muestra el banner si la app está en primer plano.
    #[unsafe(super(NSObject))]
    #[name = "VoidNotificationDelegate"]
    struct NotificationDelegate;

    unsafe impl NSObjectProtocol for NotificationDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion_handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            // Sin Sound: el sonido lo reproduce NSSound según el resultado.
            completion_handler
                .call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive_response(
            &self,
            _center: &UNUserNotificationCenter,
            _response: &UNNotificationResponse,
            completion_handler: &DynBlock<dyn Fn()>,
        ) {
            completion_handler.call(());
        }
    }
);

#[cfg(target_os = "macos")]
struct DelegateHandle(Retained<NotificationDelegate>);

// El delegado no tiene estado y sus métodos sólo llaman al handler recibido.
#[cfg(target_os = "macos")]
unsafe impl Send for DelegateHandle {}
#[cfg(target_os = "macos")]
unsafe impl Sync for DelegateHandle {}

#[cfg(target_os = "macos")]
fn install_notification_delegate(center: &UNUserNotificationCenter) {
    // El centro guarda el delegado de forma débil: lo mantenemos vivo aquí.
    static DELEGATE: std::sync::OnceLock<DelegateHandle> = std::sync::OnceLock::new();
    let handle = DELEGATE.get_or_init(|| {
        let this = NotificationDelegate::alloc();
        DelegateHandle(unsafe { msg_send![this, init] })
    });
    center.setDelegate(Some(ProtocolObject::from_ref(&*handle.0)));
}

#[cfg(target_os = "macos")]
fn native_notification_content(content: &NotificationContent) -> Retained<UNMutableNotificationContent> {
    let native = UNMutableNotificationContent::new();
    native.setTitle(&NSString::from_str(&content.title));
    native.setBody(&NSString::from_str(&content.body));
    native
}

#[cfg(target_os = "macos")]
fn native_notification_identifier() -> String {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("app.void-rift.Void.{timestamp}.{sequence}")
}

#[cfg(target_os = "macos")]
fn request_native_authorization(center: &UNUserNotificationCenter) {
    static REQUEST_AUTHORIZATION: Once = Once::new();
    REQUEST_AUTHORIZATION.call_once(|| {
        install_notification_delegate(center);
        let (done_tx, done_rx) = mpsc::channel();
        let completion = RcBlock::new(move |_: Bool, _: *mut NSError| {
            let _ = done_tx.send(());
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &completion,
        );
        // Sólo espera en el hilo de notificaciones; la interfaz sigue libre.
        let _ = done_rx.recv();
    });
}

#[cfg(target_os = "macos")]
fn send_native_notification(content: &NotificationContent) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    request_native_authorization(&center);
    let identifier = NSString::from_str(&native_notification_identifier());
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &identifier,
        &native_notification_content(content),
        None,
    );
    center.addNotificationRequest_withCompletionHandler(&request, None);

    // El contenido no lleva sonido: así conservamos Glass/Basso por resultado.
    if let Some(sound) = NSSound::soundNamed(&NSString::from_str(content.sound)) {
        sound.play();
    }
}

/// Modo captura (`--screenshot`): no se envía ninguna notificación del sistema.
static CAPTURE_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_capture_mode(on: bool) {
    CAPTURE_MODE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// ¿Se pueden enviar notificaciones del sistema ahora?
pub fn notifications_allowed() -> bool {
    !CAPTURE_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_os = "macos")]
pub fn send_system_notification(content: &NotificationContent) {
    if !notifications_allowed() {
        return;
    }
    let content = content.clone();
    std::thread::spawn(move || {
        if NSBundle::mainBundle().bundleIdentifier().is_some() {
            send_native_notification(&content);
            return;
        }

        // `cargo run` no tiene bundle: UserNotifications lanzaría una excepción.
        let args = osascript_args(&content);
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    });
}

#[cfg(not(target_os = "macos"))]
pub fn send_system_notification(_content: &NotificationContent) {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishMark {
    Succeeded,
    Failed,
}

pub fn merge_mark(existing: Option<FinishMark>, exit_code: i32) -> FinishMark {
    if existing == Some(FinishMark::Failed) || exit_code != 0 {
        FinishMark::Failed
    } else {
        FinishMark::Succeeded
    }
}

pub fn combined_mark(marks: impl IntoIterator<Item = Option<FinishMark>>) -> Option<FinishMark> {
    marks.into_iter().flatten().max_by_key(|mark| *mark == FinishMark::Failed)
}

#[cfg(test)]
mod tests {
    #[test]
    fn aviso_de_claude_te_necesita() {
        let c = needs_you_content("api", Some("Backend"));
        assert_eq!((c.title.as_str(), c.body.as_str()), ("Claude te necesita", "api · Backend"));
        assert_eq!(needs_you_content("api", None).body, "api");
        assert_eq!(needs_you_content("Backend", Some("Backend")).body, "Backend");
    }

    use super::*;

    fn completion(command: &str, exit_code: i32, elapsed_secs: f64) -> CommandCompletion {
        CommandCompletion { command: command.to_string(), exit_code, elapsed_secs, used_alt_screen: false }
    }

    fn ignore_list() -> Vec<String> {
        ["cd", "ls", "ll", "dir", "echo", "Set-Location"].into_iter().map(String::from).collect()
    }

    fn notify(command: &str) -> bool {
        should_notify(true, 0.0, &ignore_list(), &completion(command, 0, 0.1))
    }

    #[test]
    fn modo_captura_bloquea_las_notificaciones() {
        assert!(notifications_allowed());
        set_capture_mode(true);
        assert!(!notifications_allowed());
        // No debe lanzar nada ni entrar en pánico.
        send_system_notification(&notification_content(&completion("sleep 5", 0, 5.0), None));
        set_capture_mode(false);
        assert!(notifications_allowed());
    }

    #[test]
    fn skips_trivial_commands_regardless_of_case_or_path() {
        for command in ["cd ~", "ls -la", "ll", "dir", "Set-Location ..", "LS", "sudo ls", "/bin/ls -la"] {
            assert!(!notify(command), "no debería avisar de {command}");
        }
    }

    #[test]
    fn skips_windows_paths_and_powershell_named_commands() {
        assert!(!notify(r"C:\tools\LS.EXE"));
        assert!(!notify(r"C:\tools\Set-Location.ps1"));
    }

    #[test]
    fn notifies_real_commands() {
        for command in ["docker build .", "cargo test --release", "./deploy.sh"] {
            assert!(notify(command), "debería avisar de {command}");
        }
    }

    #[test]
    fn notifies_when_a_compound_command_does_real_work() {
        assert!(notify("cd app && npm run build"));
        assert!(notify("cd .. || docker compose up"));
        assert!(notify("cd .. && docker run app"));
    }

    #[test]
    fn skips_when_every_part_of_a_compound_command_is_trivial() {
        assert!(!notify("cd .. && ls"));
        assert!(!notify("cd .. ; ls -la"));
        assert!(!notify("cd .. || ll"));
        assert!(!notify("cd .. | ls"));
    }

    #[test]
    fn notifies_for_a_real_program_in_a_pipeline() {
        assert!(notify("echo hi | grep h"));
    }

    #[test]
    fn redirections_do_not_split_commands() {
        assert!(!notify("ls 2>&1"));
    }

    #[test]
    fn parse_ignore_list_trims_and_dedups() {
        assert_eq!(parse_ignore_list(" cd, ls ,,CD, dir "), ["cd", "ls", "dir"]);
    }

    #[test]
    fn empty_ignore_list_still_notifies_trivial_commands() {
        assert!(should_notify(true, 0.0, &[], &completion("cd", 0, 0.1)));
    }

    #[test]
    fn command_name_skips_assignments_and_wrappers_and_normalizes_platform_paths() {
        assert_eq!(command_name("\n  FOO=bar sudo \\/usr/bin/ls -la"), Some("ls".to_string()));
        assert_eq!(
            command_name("env FOO=bar time command /usr/bin/ls.EXE"),
            Some("ls".to_string())
        );
        assert_eq!(command_name(r"C:\tools\dir.exe"), Some("dir".to_string()));
        assert_eq!(command_name("Get-ChildItem -Force"), Some("get-childitem".to_string()));
        assert_eq!(command_name("   "), None);
    }

    #[test]
    fn skips_commands_shorter_than_threshold() {
        assert!(!should_notify(true, 10.0, &[], &completion("ls", 0, 9.9)));
        assert!(should_notify(true, 10.0, &[], &completion("cargo build", 0, 10.0)));
    }

    #[test]
    fn skips_everything_when_disabled() {
        assert!(!should_notify(false, 0.0, &[], &completion("cargo build", 0, 60.0)));
    }

    #[test]
    fn skips_blank_commands() {
        assert!(!should_notify(true, 0.0, &[], &completion("   ", 0, 5.0)));
    }

    #[test]
    fn skips_full_screen_programs_the_user_quit() {
        let mut vim = completion("vim notes.md", 0, 120.0);
        vim.used_alt_screen = true;
        assert!(!should_notify(true, 0.0, &[], &vim));
    }

    #[test]
    fn success_content_has_command_place_duration_and_success_sound() {
        let content = notification_content(&completion("npm run build", 0, 12.0), Some("web"));
        assert_eq!(content.title, "✓ Terminó: npm run build");
        assert_eq!(content.body, "En web · tardó 12.0s");
        assert_eq!(content.sound, "Glass");
    }

    #[test]
    fn failure_content_shows_exit_code_and_failure_sound() {
        let content = notification_content(&completion("cargo test", 101, 75.0), Some("api"));
        assert_eq!(content.title, "✗ Falló: cargo test");
        assert_eq!(content.body, "Salida 101 · en api · tardó 1m 15s");
        assert_eq!(content.sound, "Basso");
    }

    #[test]
    fn title_uses_only_first_line_of_multiline_commands() {
        let content = notification_content(&completion("echo a\necho b", 0, 0.5), None);
        assert_eq!(content.title, "✓ Terminó: echo a …");
        assert_eq!(content.body, "Tardó 500ms");
    }

    #[test]
    fn title_truncates_long_commands() {
        let long = "x".repeat(200);
        let content = notification_content(&completion(&long, 0, 1.0), None);
        let command_part = content.title.strip_prefix("✓ Terminó: ").unwrap();
        assert_eq!(command_part.chars().count(), 81);
        assert!(command_part.ends_with('…'));
    }

    #[test]
    fn content_without_place_omits_it() {
        let blank = notification_content(&completion("ls", 0, 2.0), Some("  "));
        assert_eq!(blank.body, "Tardó 2.0s");
        let failed = notification_content(&completion("make", 2, 2.0), None);
        assert_eq!(failed.title, "✗ Falló: make");
        assert_eq!(failed.body, "Salida 2 · tardó 2.0s");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_content_preserves_title_and_body() {
        let content = NotificationContent {
            title: "✓ Terminó: cargo test".into(),
            body: "En web · tardó 1.0s".into(),
            sound: "Glass",
        };
        let native = native_notification_content(&content);
        assert_eq!(native.title().to_string(), content.title);
        assert_eq!(native.body().to_string(), content.body);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_notification_identifiers_are_unique() {
        assert_ne!(native_notification_identifier(), native_notification_identifier());
    }

    #[test]
    fn osascript_passes_text_as_arguments_not_script() {
        let content = NotificationContent {
            title: "t".into(),
            body: "rm \"x\" & do shell script \"evil\"".into(),
            sound: "Glass",
        };
        let args = osascript_args(&content);
        let separator = args.iter().position(|a| a == "--").expect("argv separator");
        assert!(args[..separator].iter().all(|a| !a.contains("evil")));
        assert_eq!(&args[separator + 1..], &[content.body.clone(), "t".to_string(), "Glass".to_string()]);
    }

    #[test]
    fn failure_mark_sticks_until_seen() {
        let mark = merge_mark(None, 1);
        assert_eq!(merge_mark(Some(mark), 0), FinishMark::Failed);
    }

    #[test]
    fn success_mark_turns_into_failure_on_later_error() {
        assert_eq!(merge_mark(Some(FinishMark::Succeeded), 2), FinishMark::Failed);
        assert_eq!(merge_mark(None, 0), FinishMark::Succeeded);
    }

    #[test]
    fn combined_mark_prefers_failure_and_ignores_unmarked_tabs() {
        assert_eq!(combined_mark([None, None]), None);
        assert_eq!(combined_mark([None, Some(FinishMark::Succeeded)]), Some(FinishMark::Succeeded));
        assert_eq!(
            combined_mark([Some(FinishMark::Succeeded), Some(FinishMark::Failed), None]),
            Some(FinishMark::Failed)
        );
    }
}
