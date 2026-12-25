//! From the end of a recording to its text: what dictation and voice commands have in common.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::audio_input::{AudioInput, Recording};
use tool_core::cue::{Cue, CuePlayer};
use tool_core::notification::{Notification, Notifier};
use tool_core::speech::{LanguageRequest, SpeechRecognizer, Transcript};
use tool_core::stop_switch::StopSwitch;

use crate::console::{Color, StatusLines};

/// Where the user learns what has become of an action.
#[derive(Clone)]
pub struct Feedback {
    pub log: Arc<dyn ActivityLog>,
    pub console: Arc<dyn StatusLines>,
    pub notifier: Arc<dyn Notifier>,
    pub cues: Arc<dyn CuePlayer>,
}

pub trait Stopwatch: Send + Sync {
    /// Time since a moment that never changes.
    fn elapsed(&self) -> Duration;
}

/// The words in which dictation and commands differ.
pub struct Wording {
    /// Beginning of the tags in the log.
    pub tag: &'static str,
    /// Title of the popup when there is no text.
    pub failure_title: &'static str,
    pub subject_label: &'static str,
    pub subject: &'static str,
    /// The recording as the beginning of a sentence.
    pub recording: &'static str,
    /// What the console shows while the recognition works.
    pub progress: &'static str,
    /// What the console shows before the reason of an error.
    pub error: &'static str,
    pub no_audio: &'static str,
    pub silent: &'static str,
    pub nothing_recognized: &'static str,
}

/// A recording together with its text.
pub struct Heard {
    pub recording: Recording,
    pub text: String,
    /// How long the recognition took.
    pub elapsed: Duration,
}

/// Turns the recording that is running into text.
#[derive(Clone)]
pub struct Recognition {
    pub audio: Arc<dyn AudioInput>,
    pub recognizer: Arc<dyn SpeechRecognizer>,
    pub feedback: Feedback,
    pub stopwatch: Arc<dyn Stopwatch>,
    /// Shorter recordings are dropped. In seconds.
    pub min_duration: f64,
    /// Used when the program ends. After that nobody waits for a text any more.
    pub stopping: StopSwitch,
}

/// Why there is no text, in the words of the console, the log and the popup.
struct Explanation {
    console: String,
    log: String,
    popup: String,
}

impl Recognition {
    /// Ends the recording and returns its text.
    ///
    /// `None` means that nothing is left to do: the user knows already why there is no text, or the program
    /// ends.
    pub fn hear(&self, wording: &Wording, language: &LanguageRequest) -> Result<Option<Heard>, String> {
        let recording = self.audio.stop();
        if self.stopping.is_stopped() {
            return Ok(None);
        }
        let Some(recording) = recording.map_err(|error| error.to_string())? else {
            self.explain(wording, wording.no_audio());
            return Ok(None);
        };
        self.feedback.log.info(&recording_line(wording, &recording));
        if let Some(flaw) = self.flaw(wording, &recording) {
            self.explain(wording, flaw);
            return Ok(None);
        }
        self.recognize(wording, recording, language)
    }

    fn recognize(
        &self,
        wording: &Wording,
        recording: Recording,
        language: &LanguageRequest,
    ) -> Result<Option<Heard>, String> {
        let progress = format!("{} ({:.1}s)...", wording.progress, recording.duration_seconds());
        self.feedback.console.print(Color::Yellow, &progress);
        let started = self.stopwatch.elapsed();
        let transcript = self.recognizer.transcribe(&recording.samples, language);
        let elapsed = self.stopwatch.elapsed() - started;
        if self.stopping.is_stopped() {
            return Ok(None);
        }
        let transcript = transcript.map_err(|error| error.to_string())?;
        self.feedback.log.info(&transcript_line(wording, &transcript));
        if transcript.text.is_empty() {
            self.explain(wording, wording.nothing_recognized(&recording));
            return Ok(None);
        }
        Ok(Some(Heard { recording, text: transcript.text, elapsed }))
    }

    /// A short recording is not called silent: the user has only let go of the key too early.
    fn flaw(&self, wording: &Wording, recording: &Recording) -> Option<Explanation> {
        if recording.duration_seconds() < self.min_duration {
            Some(wording.too_short(recording))
        } else if recording.is_silent() {
            Some(wording.silent(recording))
        } else {
            None
        }
    }

    fn explain(&self, wording: &Wording, explanation: Explanation) {
        let Explanation { console, log, popup } = explanation;
        self.feedback.console.print(Color::Yellow, &console);
        self.feedback.log.info(&log);
        self.feedback.notifier.show(wording.failure(popup));
    }

    /// `popup` tells the user about the same error.
    pub fn report_error(&self, wording: &Wording, error: &str, popup: Notification) {
        let Feedback { log, console, notifier, cues } = &self.feedback;
        console.print(Color::Red, &format!("{}: {error}", wording.error));
        log.error(&format!("{:<13}| finalize crashed: {error}", format!("{}_ERROR", wording.tag)));
        cues.play(Cue::VoiceError);
        notifier.show(popup);
    }
}

impl Wording {
    pub fn failure(&self, message: impl Into<String>) -> Notification {
        Notification::failure(self.failure_title, message).with_subject(self.subject_label, self.subject)
    }

    fn no_audio(&self) -> Explanation {
        Explanation {
            console: "No audio captured.".to_owned(),
            log: self.empty_line("no audio captured"),
            popup: self.no_audio.to_owned(),
        }
    }

    fn too_short(&self, recording: &Recording) -> Explanation {
        let duration = recording.duration_seconds();
        let tag = format!("{}_SKIP", self.tag);
        Explanation {
            console: format!("Too short ({duration:.1}s), skipped."),
            log: format!("{tag:<13}| duration={duration:.2}s {} (below min)", levels(recording)),
            popup: format!("{} was too short ({duration:.1}s).", self.recording),
        }
    }

    fn silent(&self, recording: &Recording) -> Explanation {
        Explanation {
            console: format!("{} is silent; check microphone input.", self.recording),
            log: self.empty_line(&format!("silent audio {}", levels(recording))),
            popup: self.silent.to_owned(),
        }
    }

    fn nothing_recognized(&self, recording: &Recording) -> Explanation {
        let figures = format!("duration={:.2}s {}", recording.duration_seconds(), levels(recording));
        Explanation {
            console: "Nothing recognized.".to_owned(),
            log: self.empty_line(&format!("nothing recognized {figures}")),
            popup: self.nothing_recognized.to_owned(),
        }
    }

    fn empty_line(&self, reason: &str) -> String {
        format!("{:<13}| {reason}", format!("{}_EMPTY", self.tag))
    }
}

/// What the user reads after a panic. The panic hook has written the details to the log.
pub(crate) const INTERNAL_ERROR: &str = "internal error, see activity.log";

/// Runs a step of the work. A panic becomes an error like any other, because the user has to hear about it.
pub(crate) fn guarded<T>(step: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(step)).unwrap_or_else(|_| Err(INTERNAL_ERROR.to_owned()))
}

/// Loudness for the log.
pub(crate) fn levels(recording: &Recording) -> String {
    format!("rms={:.6} peak={:.6}", recording.rms, recording.peak)
}

fn recording_line(wording: &Wording, recording: &Recording) -> String {
    format!(
        "{}_AUDIO  | duration={:.2}s samples={} {} input={}",
        wording.tag,
        recording.duration_seconds(),
        recording.samples.len(),
        levels(recording),
        recording.input,
    )
}

fn transcript_line(wording: &Wording, transcript: &Transcript) -> String {
    let timings = transcript.timings;
    format!(
        "{}_ASR    | speech={:.2}s lang={} p={} vad={:.0}ms detect={:.0}ms decode={:.0}ms",
        wording.tag,
        transcript.speech_seconds,
        transcript.language.as_deref().unwrap_or("-"),
        transcript.probability.map_or_else(|| "-".to_owned(), |probability| format!("{probability:.2}")),
        timings.silence_cutting,
        timings.language_detection,
        timings.decoding,
    )
}
