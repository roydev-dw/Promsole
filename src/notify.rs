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

pub fn notification_content(completion: &CommandCompletion) -> NotificationContent {
    let succeeded = completion.exit_code == 0;
    let title = if succeeded {
        "✓ Comando terminado".to_string()
    } else {
        format!("✗ Comando falló (salida {})", completion.exit_code)
    };
    let body = format!(
        "{} · {}",
        command_summary(&completion.command),
        crate::pane_ui::fmt_duration(completion.elapsed_secs)
    );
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
pub fn send_system_notification(content: &NotificationContent) {
    let args = osascript_args(content);
    std::thread::spawn(move || {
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
    fn success_content_has_command_duration_and_success_sound() {
        let content = notification_content(&completion("npm run build", 0, 12.0));
        assert_eq!(content.title, "✓ Comando terminado");
        assert_eq!(content.body, "npm run build · 12.0s");
        assert_eq!(content.sound, "Glass");
    }

    #[test]
    fn failure_content_shows_exit_code_and_failure_sound() {
        let content = notification_content(&completion("cargo test", 101, 75.0));
        assert_eq!(content.title, "✗ Comando falló (salida 101)");
        assert_eq!(content.body, "cargo test · 1m 15s");
        assert_eq!(content.sound, "Basso");
    }

    #[test]
    fn body_uses_only_first_line_of_multiline_commands() {
        let content = notification_content(&completion("echo a\necho b", 0, 0.5));
        assert_eq!(content.body, "echo a … · 500ms");
    }

    #[test]
    fn body_truncates_long_commands() {
        let long = "x".repeat(200);
        let content = notification_content(&completion(&long, 0, 1.0));
        let command_part = content.body.split(" · ").next().unwrap();
        assert_eq!(command_part.chars().count(), 81);
        assert!(command_part.ends_with('…'));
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
