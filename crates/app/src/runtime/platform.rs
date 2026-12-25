//! What the runtime needs from the operating system and from the other parts of the program.

use std::io;
use std::sync::Arc;

use tool_core::audio_input::AudioInput;
use tool_core::clipboard::Clipboard;
use tool_core::config::Settings;
use tool_core::device_reference::DeviceReference;
use tool_core::focus_guard::FocusGuard;
use tool_core::hotkey_event::{HotkeyEvent, Mode};
use tool_core::insertion::TextOutput;
use tool_core::process_target::ProcessKiller;
use tool_core::screen::{ScreenControl, ScreenError};
use tool_core::speech::{EngineLauncher, StartFailure};

use crate::log_file::TrayLog;

/// Ends something that runs in the background.
pub type EndCall = Box<dyn FnOnce() + Send>;

/// Hears about every key press.
pub type KeyListener = Box<dyn FnMut(HotkeyEvent) + Send>;

/// Creates the services one after another. Each method is called once at most, except
/// [`restart`](Self::restart) and those for the microphone: after a failed start the menu gets new ones.
///
/// Errors are texts for the user. An error of [`text_output`](Self::text_output) names the setting that has
/// to be changed.
pub trait Platform: Send + Sync {
    /// The keys that this configuration may use. Nothing listens to them yet.
    fn keys(&self, settings: &Settings) -> Box<dyn KeySource>;

    fn text_output(&self, settings: &Settings) -> Result<Arc<dyn TextOutput>, String>;

    /// The one that `text_output` uses, too.
    fn clipboard(&self) -> Arc<dyn Clipboard>;

    fn focus_guard(&self) -> Box<dyn FocusGuard>;

    fn process_killer(&self) -> Arc<dyn ProcessKiller>;

    fn microphone_file(&self) -> Box<dyn MicrophoneFile>;

    /// `device` counts, not the microphone of the settings.
    fn audio(&self, settings: &Settings, device: DeviceReference) -> Arc<dyn AudioInput>;

    /// Checks the settings of the recognition. Nothing is loaded yet.
    fn engine_launcher(&self, settings: &Settings) -> Result<Box<dyn EngineLauncher>, StartFailure>;

    /// Is called only when `screen.enabled` is set.
    fn screen(&self, settings: &Settings) -> Result<Arc<dyn ScreenControl>, ScreenError>;

    /// Begins to check the web addresses. The result only gives the signal to end and does not wait.
    fn endpoint_monitor(&self, settings: &Settings) -> io::Result<EndCall>;

    /// Starts this program again. The new process waits until this one has ended, and outlives it.
    fn restart(&self) -> io::Result<()>;
}

pub trait KeySource: Send {
    /// Returns the number that the events of this key carry.
    fn bind(&mut self, key: &str, mode: Mode) -> Result<usize, String>;

    /// Begins to listen. After the call that ends it no event arrives any more.
    ///
    /// The listener is dropped as soon as no event can come: at the end, or when the thread behind it has
    /// panicked.
    fn start(self: Box<Self>, listener: KeyListener) -> Result<EndCall, String>;
}

/// The file with the microphone that is used instead of the one in `config.yaml`. It outlives the program.
pub trait MicrophoneFile: Send {
    /// The content, when it has changed since the last call. The first call may report it in any case.
    ///
    /// Is called once per second. As long as the file cannot be read, only the first call fails.
    fn poll_change(&mut self) -> io::Result<Option<MicrophoneChange>>;

    fn write(&self, microphone: &str) -> io::Result<()>;

    /// A missing file is no error.
    fn clear(&self) -> io::Result<()>;
}

/// What the file says now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicrophoneChange {
    /// `None` when the file is missing or empty.
    pub microphone: Option<String>,
}

/// The short log about starts and stops: `whisper-tray.log`.
pub trait ProgramLog: Send + Sync {
    fn line(&self, text: &str);
}

impl ProgramLog for TrayLog {
    fn line(&self, text: &str) {
        // The method of the type, not this one of the trait.
        TrayLog::line(self, text);
    }
}
