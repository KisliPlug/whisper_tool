//! Dictation: speech becomes text in the window that the user works in.

mod utterance;

use std::sync::Arc;
use std::time::Duration;

use tool_core::clipboard::Clipboard;
use tool_core::cue::Cue;
use tool_core::insertion::{InsertOutcome, NotSent, TextOutput, WindowId};
use tool_core::notification::Notification;
use tool_core::screen::ScreenControl;
use tool_core::speech::LanguageRequest;
use tool_core::text::{quoted, shorten};
use tool_os::error_text;

use crate::console::Color;
pub use utterance::{Feedback, Heard, Recognition, Stopwatch, Wording};
pub(crate) use utterance::{INTERNAL_ERROR, guarded, levels};

/// Title of every popup about a phrase that has been lost.
pub(crate) const FAILURE_TITLE: &str = "Voice Input Failed";

const WORDING: Wording = Wording {
    tag: "VOICE",
    failure_title: FAILURE_TITLE,
    subject_label: "Action",
    subject: "voice-input",
    recording: "Voice recording",
    progress: "◆ Transcribing",
    error: "Transcription error",
    no_audio: "No audio was captured for voice input.",
    silent: "The voice recording was silent. Check the selected microphone input.",
    nothing_recognized: "Speech was captured, but nothing was recognized.",
};

/// How much of a long text the popup shows.
const PREVIEW_LENGTH: usize = 220;

/// Everything that happens to a dictated phrase after the key has been released.
pub struct Dictation {
    pub recognition: Recognition,
    pub output: Arc<dyn TextOutput>,
    pub clipboard: Arc<dyn Clipboard>,
    /// `None` when screenshots and videos are switched off.
    pub screen: Option<Arc<dyn ScreenControl>>,
}

/// Where the text has arrived, in the words of the console, the log and the popup.
struct Arrival {
    console: &'static str,
    log: &'static str,
    popup: Notification,
}

impl Arrival {
    fn pasted() -> Self {
        let message = "Text sent to the active window and copied to clipboard.";
        Self {
            console: "pasted & copied",
            log: "pasted=True",
            popup: Notification::success("Voice Input Ready", message),
        }
    }

    /// The user has to paste the text, so the popup must not look like all others.
    fn copied() -> Self {
        let message = "Text copied to clipboard; automatic paste failed.";
        Self {
            console: "copied",
            log: "pasted=False",
            popup: Notification::failure("Voice Input Not Pasted", message),
        }
    }
}

impl Dictation {
    /// `target` is the window that was in front when the key went down.
    pub fn run(&self, target: Option<WindowId>) {
        if let Err(error) = guarded(|| self.dictate(target)) {
            let popup = WORDING.failure(format!("Voice processing failed: {error}"));
            self.recognition.report_error(&WORDING, &error, popup);
        }
    }

    fn dictate(&self, target: Option<WindowId>) -> Result<(), String> {
        let started = self.recognition.stopwatch.elapsed();
        let Some(heard) = self.recognition.hear(&WORDING, &LanguageRequest::Configured)? else {
            return Ok(());
        };
        let outcome = self.insert(&heard.text, target);
        let total = self.recognition.stopwatch.elapsed() - started;
        if self.recognition.stopping.is_stopped() {
            // The end of the program may have cut the text off. That is not worth a popup any more.
            return Ok(());
        }
        match outcome {
            InsertOutcome::Sent => self.report_text(&heard, Arrival::pasted(), total),
            InsertOutcome::CopiedOnly(_) => self.report_text(&heard, Arrival::copied(), total),
            InsertOutcome::Failed(error) => self.report_lost_text(&heard.text, &error),
        }
        Ok(())
    }

    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome {
        let is_picking = self.screen.as_ref().is_some_and(|screen| screen.activity().picking);
        if !is_picking {
            return self.output.insert(text, target);
        }
        // The picker covers the window and has the keyboard: the paste keys would close it.
        match self.clipboard.set_text(text) {
            Ok(()) => InsertOutcome::CopiedOnly(NotSent::TargetLost),
            Err(error) => InsertOutcome::Failed(error_text(&error)),
        }
    }

    fn report_text(&self, heard: &Heard, arrival: Arrival, total: Duration) {
        let Heard { recording, text, elapsed } = heard;
        let (elapsed, total) = (elapsed.as_secs_f64(), total.as_secs_f64());
        let feedback = &self.recognition.feedback;
        feedback.console.print(Color::Green, &format!("✓ \"{text}\" ({elapsed:.1}s) — {}", arrival.console));
        feedback.log.info(&format!(
            "VOICE_OK     | duration={:.2}s elapsed={elapsed:.2}s total={total:.2}s {} {} text={}",
            recording.duration_seconds(),
            levels(recording),
            arrival.log,
            quoted(text),
        ));
        feedback.notifier.show(about_text(arrival.popup, text));
    }

    fn report_lost_text(&self, text: &str, error: &str) {
        let Feedback { log, console, notifier, cues } = &self.recognition.feedback;
        console.print(Color::Red, &format!("✗ \"{text}\" — neither pasted nor copied: {error}"));
        log.error(&format!("VOICE_ERROR  | neither pasted nor copied: {error} text={}", quoted(text)));
        cues.play(Cue::VoiceError);
        let message = format!("The text was neither pasted nor copied: {error}");
        notifier.show(about_text(Notification::failure(WORDING.failure_title, message), text));
    }
}

fn about_text(popup: Notification, text: &str) -> Notification {
    popup
        .with_subject("Action", "paste + clipboard")
        .with_detail(format!("Heard: {}", shorten(text, PREVIEW_LENGTH)))
}
