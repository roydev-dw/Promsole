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
const NOTIFICATION_SCRIPT: [&str; 3] = [
    "on run argv",
    "display notification (item 1 of argv) with title (item 2 of argv) sound name (item 3 of argv)",
    "end run",
];

pub fn should_notify(enabled: bool, min_secs: f32, completion: &CommandCompletion) -> bool {
    enabled
        && !completion.used_alt_screen
        && !completion.command.trim().is_empty()
        && completion.elapsed_secs >= f64::from(min_secs)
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
    #[name = "PromsoleNotificationDelegate"]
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
    format!("app.promsole.Promsole.{timestamp}.{sequence}")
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

#[cfg(target_os = "macos")]
pub fn send_system_notification(content: &NotificationContent) {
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
    use super::*;

    fn completion(command: &str, exit_code: i32, elapsed_secs: f64) -> CommandCompletion {
        CommandCompletion { command: command.to_string(), exit_code, elapsed_secs, used_alt_screen: false }
    }

    #[test]
    fn notifies_every_command_with_zero_threshold() {
        assert!(should_notify(true, 0.0, &completion("ls", 0, 0.01)));
    }

    #[test]
    fn skips_commands_shorter_than_threshold() {
        assert!(!should_notify(true, 10.0, &completion("ls", 0, 9.9)));
        assert!(should_notify(true, 10.0, &completion("cargo build", 0, 10.0)));
    }

    #[test]
    fn skips_everything_when_disabled() {
        assert!(!should_notify(false, 0.0, &completion("cargo build", 0, 60.0)));
    }

    #[test]
    fn skips_blank_commands() {
        assert!(!should_notify(true, 0.0, &completion("   ", 0, 5.0)));
    }

    #[test]
    fn skips_full_screen_programs_the_user_quit() {
        let mut vim = completion("vim notes.md", 0, 120.0);
        vim.used_alt_screen = true;
        assert!(!should_notify(true, 0.0, &vim));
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
