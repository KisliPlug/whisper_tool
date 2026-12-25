//! One list of everything that the program does, as lines that a person can read.

use std::fmt::Debug;
use std::mem;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::cue::{Cue, CuePlayer};
use tool_core::notification::{Notification, Notifier};
use tool_core::recording_indicator::RecordingIndicator;
use tool_core::recording_mode::RecordingMode;
use tool_core::tray::{BalloonKind, MicrophoneMenu, MicrophoneName, Tray, TrayStatus};
use whisper_tool::console::{Color, StatusLines};
use whisper_tool::runtime::platform::ProgramLog;

/// Only ends a test that would hang otherwise.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Trace {
    lines: Mutex<Vec<String>>,
    added: Condvar,
    /// When the microphones in the menu were read.
    listed_at: Mutex<Option<Instant>>,
}

impl Trace {
    pub(crate) fn add(&self, line: impl Into<String>) {
        self.lines.lock().unwrap().push(line.into());
        self.added.notify_all();
    }

    /// Everything since the last call.
    pub(crate) fn take(&self) -> Vec<String> {
        mem::take(&mut *self.lines.lock().unwrap())
    }

    /// Everything since the last call that begins with one of these words.
    pub(crate) fn take_only(&self, beginnings: &[&str]) -> Vec<String> {
        let mut lines = self.take();
        lines.retain(|line| beginnings.iter().any(|beginning| line.starts_with(beginning)));
        lines
    }

    pub(crate) fn listed_at(&self) -> Option<Instant> {
        *self.listed_at.lock().unwrap()
    }

    /// Waits for what another thread does.
    pub(crate) fn wait_for(&self, line: &str) {
        let is_missing = |lines: &mut Vec<String>| !lines.iter().any(|other| other == line);
        let lines = self.lines.lock().unwrap();
        let (lines, _) = self.added.wait_timeout_while(lines, PATIENCE, is_missing).unwrap();
        assert!(lines.iter().any(|other| other == line), "`{line}` is missing in {lines:#?}");
    }
}

/// The name of a variant as an ordinary word.
pub(crate) fn word(variant: impl Debug) -> String {
    format!("{variant:?}").to_lowercase()
}

/// `popup title | message | Label: subject | detail | 8 s`, without the parts that are missing.
pub(crate) fn popup_line(popup: &Notification) -> String {
    let kind = if popup.succeeded { "popup" } else { "popup failed" };
    let mut parts = vec![popup.title.clone(), popup.message.clone()];
    parts.extend(popup.subject_line());
    parts.extend(popup.detail.clone());
    parts.extend(popup.lifetime.map(|lifetime| format!("{} s", lifetime.as_secs())));
    format!("{kind} {}", parts.join(" | "))
}

impl ActivityLog for Trace {
    fn write(&self, severity: Severity, line: &str) {
        self.add(format!("log {} {line}", word(severity)));
    }
}

impl StatusLines for Trace {
    fn print(&self, color: Color, text: &str) {
        self.add(format!("print {} {text}", word(color)));
    }
}

impl Notifier for Trace {
    fn show(&self, notification: Notification) {
        self.add(popup_line(&notification));
    }
}

impl CuePlayer for Trace {
    fn play(&self, cue: Cue) {
        self.add(format!("cue {cue:?}"));
    }
}

impl RecordingIndicator for Trace {
    fn show(&self, mode: RecordingMode, device_label: Option<&str>) {
        self.add(format!("indicator {} {}", word(mode), device_label.unwrap_or("?")));
    }

    fn hide(&self) {
        self.add("indicator off");
    }
}

impl ProgramLog for Trace {
    fn line(&self, text: &str) {
        self.add(format!("program_log {text}"));
    }
}

impl Tray for Trace {
    fn set_status(&self, status: TrayStatus) {
        self.add(format!("tray {status:?}"));
    }

    fn balloon(&self, title: &str, text: &str, kind: BalloonKind) {
        self.add(format!("balloon {} {title} | {text}", word(kind)));
    }

    /// An asterisk marks the microphone that the system uses by default.
    fn set_microphones(&self, menu: MicrophoneMenu) {
        let MicrophoneMenu { devices, listed_at, active, configured } = menu;
        *self.listed_at.lock().unwrap() = listed_at;
        let mark =
            |device: MicrophoneName| format!("{}{}", if device.is_default { "*" } else { "" }, device.name);
        let devices: Vec<_> = devices.into_iter().map(mark).collect();
        let configured = configured.as_deref().unwrap_or("nothing");
        self.add(format!("menu {} | active {active:?} | configured {configured}", devices.join(", ")));
    }
}
