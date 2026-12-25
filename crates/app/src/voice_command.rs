//! Voice commands: speech ends programs.

use std::sync::Arc;

use tool_core::commands::{KillCommand, parse_command};
use tool_core::notification::Notification;
use tool_core::process_target::ProcessKiller;
use tool_core::speech::LanguageRequest;
use tool_core::text::quoted;
use tool_os::error_text;

use crate::console::Color;
use crate::dictation::{Heard, Recognition, Wording, guarded, levels};

const WORDING: Wording = Wording {
    tag: "CMD",
    failure_title: "Command Failed",
    subject_label: "Command",
    subject: "voice-command",
    recording: "Command recording",
    progress: "◆ Transcribing command",
    error: "Command error",
    no_audio: "No audio was captured for the command hotkey.",
    silent: "The command recording was silent. Check the selected microphone input.",
    nothing_recognized: "Speech was captured, but no command was recognized.",
};

/// Everything that happens to a spoken command after the key has been released.
pub struct VoiceCommand {
    pub recognition: Recognition,
    pub language: LanguageRequest,
    pub killer: Arc<dyn ProcessKiller>,
}

struct Outcome {
    succeeded: bool,
    /// Names the command in the popup.
    command: String,
    message: String,
}

impl Outcome {
    fn unrecognized(message: String) -> Self {
        Self { succeeded: false, command: "unrecognized-command".to_owned(), message }
    }
}

impl VoiceCommand {
    pub fn run(&self) {
        match guarded(|| self.recognition.hear(&WORDING, &self.language)) {
            Ok(Some(heard)) => {
                let obey = || {
                    self.obey(&heard);
                    Ok(())
                };
                if let Err(error) = guarded(obey) {
                    self.report_error(&heard.text, &error);
                }
            }
            Ok(None) => {}
            Err(error) => self.report_error("<none>", &error),
        }
    }

    fn obey(&self, heard: &Heard) {
        let Heard { recording, text, elapsed } = heard;
        let feedback = &self.recognition.feedback;
        feedback.log.info(&format!(
            "CMD_TEXT     | duration={:.2}s elapsed={:.2}s {} lang={} text={}",
            recording.duration_seconds(),
            elapsed.as_secs_f64(),
            levels(recording),
            language_name(&self.language),
            quoted(text),
        ));
        feedback.console.print(Color::Cyan, &format!("Heard: \"{text}\""));
        let outcome = match parse_command(text) {
            Some(command) => self.kill(&command),
            None => self.refuse(text),
        };
        let (color, sign) = if outcome.succeeded { (Color::Green, '✓') } else { (Color::Yellow, '?') };
        feedback.console.print(color, &format!("{sign} {}", outcome.message));
        feedback.notifier.show(popup(outcome, text));
    }

    fn kill(&self, command: &KillCommand) -> Outcome {
        let target = command.target.as_str();
        let (succeeded, result) = match self.killer.kill_matching(&command.target) {
            Ok(names) if names.is_empty() => (false, ": no matching process".to_owned()),
            Ok(names) => (true, format!(": killed {} ({})", names.len(), names.join(", "))),
            Err(error) => (false, format!(" failed: {}", error_text(&error))),
        };
        let message =
            format!("kill_process target={} (spoken={}){result}", quoted(target), quoted(&command.spoken));
        self.recognition.feedback.log.info(&format!("CMD_EXEC     | action=kill_process | {message}"));
        Outcome { succeeded, command: format!("task-kill-{target}"), message }
    }

    fn refuse(&self, text: &str) -> Outcome {
        let message = format!("no command matched: {}", quoted(text));
        self.recognition.feedback.log.info(&format!("CMD_UNKNOWN  | {message}"));
        Outcome::unrecognized(message)
    }

    fn report_error(&self, spoken_text: &str, error: &str) {
        let outcome = Outcome::unrecognized(format!("{}: {error}", WORDING.error));
        self.recognition.report_error(&WORDING, error, popup(outcome, spoken_text));
    }
}

/// For the log.
fn language_name(language: &LanguageRequest) -> &str {
    match language {
        LanguageRequest::Configured => "None",
        LanguageRequest::Automatic => "auto",
        LanguageRequest::Forced(code) => code,
    }
}

fn popup(outcome: Outcome, spoken_text: &str) -> Notification {
    let popup = if outcome.succeeded {
        Notification::success("Command Completed", outcome.message)
    } else {
        Notification::failure(WORDING.failure_title, outcome.message)
    };
    popup.with_subject(WORDING.subject_label, outcome.command).with_detail(format!("Heard: {spoken_text}"))
}
