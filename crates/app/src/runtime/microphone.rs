//! Which microphone is used: the choice in the menu, the file that remembers it, and the change itself.

use std::io;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tool_core::audio_input::{AudioInput, InputDevice, StartError, WARM_UP_LIMIT};
use tool_core::config::Settings;
use tool_core::device_reference::DeviceReference;
use tool_core::mutex::lock;
use tool_core::notification::Notification;
use tool_core::tray::{BalloonKind, MicrophoneChoice, MicrophoneMenu, MicrophoneName};
use tool_os::error_text;

use super::Context;
use super::message::{Message, tell};
use super::platform::MicrophoneFile;
use super::scheduler::JobQueue;
use crate::console::Color;
use crate::dictation::Feedback;

/// Stands in the file when the user wants whatever the system uses at the moment.
const SYSTEM_DEFAULT: &str = "default";
/// How soon a change of the file is noticed.
const FILE_PAUSE: Duration = Duration::from_secs(1);

pub(super) struct Microphone {
    context: Context,
    /// From `config.yaml`.
    configured: DeviceReference,
    audio: Arc<dyn AudioInput>,
    /// For everything that waits for a driver.
    jobs: JobQueue,
    state: Mutex<State>,
}

struct State {
    file: Box<dyn MicrophoneFile>,
    /// The content of the file, as it was last read or written here.
    remembered: Option<String>,
    /// What the audio service has been told to use.
    in_use: DeviceReference,
    /// For the menu.
    devices: Vec<MicrophoneName>,
    /// When the devices were read.
    listed_at: Option<Instant>,
}

impl Microphone {
    /// Creates the audio service for the microphone of the file, or else of the configuration.
    pub(super) fn new(context: &Context, settings: &Settings) -> Self {
        let mut file = context.platform.microphone_file();
        let remembered = match file.poll_change() {
            Ok(change) => change.and_then(|change| change.microphone),
            Err(error) => {
                report_unreadable_file(context, &error);
                None
            }
        };
        let configured = settings.input_device.clone();
        let in_use = resolve(remembered.as_deref(), &configured);
        let audio = context.platform.audio(settings, in_use.clone());
        let jobs = JobQueue::new("microphone", Arc::clone(&context.scheduler));
        let state = Mutex::new(State { file, remembered, in_use, devices: vec![], listed_at: None });
        Self { context: context.clone(), configured, audio, jobs, state }
    }

    pub(super) fn audio(&self) -> &Arc<dyn AudioInput> {
        &self.audio
    }

    /// Fills the menu, and looks after the file for as long as somebody needs the microphone.
    pub(super) fn begin(self: &Arc<Self>) {
        self.refresh_devices();
        let microphone = Arc::downgrade(self);
        let look = move || {
            let Some(microphone) = microphone.upgrade() else { return ControlFlow::Break(()) };
            microphone.check_file();
            ControlFlow::Continue(())
        };
        self.context.scheduler.repeat(FILE_PAUSE, "microphone-file", Box::new(look));
    }

    /// Remembers what the user has chosen in the menu. The microphone itself changes when no dictation is
    /// running.
    pub(super) fn choose(&self, choice: MicrophoneChoice) {
        let microphone = match choice {
            MicrophoneChoice::SystemDefault => Some(SYSTEM_DEFAULT.to_owned()),
            MicrophoneChoice::FromConfig => None,
            MicrophoneChoice::Named(name) => Some(name),
        };
        match self.remember(microphone.clone()) {
            Ok(()) => {
                self.confirm_choice(microphone.as_deref());
                self.announce_choice();
            }
            Err(error) => {
                let action = if microphone.is_some() { "write" } else { "clear" };
                let error = error_text(&error);
                self.context.program_log.line(&format!("Could not {action} microphone override: {error}"));
                self.show_balloon(&format!("Could not switch microphone: {error}"), BalloonKind::Error);
            }
        }
    }

    fn remember(&self, microphone: Option<String>) -> io::Result<()> {
        // Held while the file changes, so that the watcher does not take our own change for news.
        let mut state = lock(&self.state);
        match &microphone {
            Some(name) => state.file.write(name)?,
            None => state.file.clear()?,
        }
        state.remembered = microphone;
        Ok(())
    }

    fn confirm_choice(&self, microphone: Option<&str>) {
        let program_log = &self.context.program_log;
        if let Some(name) = microphone {
            program_log.line(&format!("Tray: microphone override set to '{name}'"));
            self.show_balloon(&format!("Voice input switches to: {name}"), BalloonKind::Info);
        } else {
            program_log.line("Tray: microphone override cleared");
            self.show_balloon("Voice input follows config.yaml again.", BalloonKind::Info);
        }
    }

    fn show_balloon(&self, text: &str, kind: BalloonKind) {
        self.context.tray.balloon("Microphone", text, kind);
    }

    /// Notices when somebody else has changed the file. A file that cannot be read changes nothing.
    fn check_file(&self) {
        let mut state = lock(&self.state);
        match state.file.poll_change() {
            Ok(Some(change)) if change.microphone != state.remembered => {
                state.remembered = change.microphone;
                drop(state);
                self.announce_choice();
            }
            Ok(_) => {}
            Err(error) => report_unreadable_file(&self.context, &error),
        }
    }

    fn announce_choice(&self) {
        self.show_menu();
        tell(&self.context.messages, Message::MicrophoneChosen);
    }

    /// Reads the device list again and shows it in the menu. Returns at once.
    pub(super) fn refresh_devices(self: &Arc<Self>) {
        let microphone = Arc::clone(self);
        self.jobs.push(move || microphone.list_devices());
    }

    fn list_devices(&self) {
        let devices = self.audio.devices();
        if self.context.stopping.is_stopped() {
            return;
        }
        match devices {
            Ok(devices) => {
                let name =
                    |device: InputDevice| MicrophoneName { name: device.name, is_default: device.is_default };
                let mut state = lock(&self.state);
                state.devices = devices.into_iter().map(name).collect();
                state.listed_at = Some(Instant::now());
            }
            Err(error) => self.context.program_log.line(&format!("Microphone list failed: {error}")),
        }
        self.show_menu();
    }

    fn show_menu(&self) {
        let state = lock(&self.state);
        self.context.tray.set_microphones(MicrophoneMenu {
            devices: state.devices.clone(),
            listed_at: state.listed_at,
            active: choice(state.remembered.as_deref()),
            configured: match &self.configured {
                DeviceReference::SystemDefault => None,
                DeviceReference::Index(index) => Some(index.to_string()),
                DeviceReference::Name(name) => Some(name.clone()),
            },
        });
    }

    /// Opens the microphone for the first time. The program starts without it, too. Can take five seconds.
    pub(super) fn prepare(&self) {
        // The user may have chosen another one while the model was loading.
        self.adopt_choice();
        if let Err(error) = self.warm_up() {
            let feedback = &self.context.feedback;
            feedback.log.error(&format!("AUDIO_ERROR  | warmup failed: {error}"));
            feedback.console.print(Color::Red, &format!("Microphone warmup failed: {error}"));
        }
    }

    /// Changes to the microphone that has been chosen last, unless it is in use already. Returns at once.
    ///
    /// Call it only when nobody is speaking. The change itself does not wait for a driver, so it is complete
    /// before the next key press.
    pub(super) fn follow_choice(self: &Arc<Self>) {
        if self.adopt_choice() {
            let microphone = Arc::clone(self);
            self.jobs.push(move || microphone.warm_up_after_change());
        }
    }

    fn warm_up_after_change(&self) {
        if let Err(error) = self.warm_up() {
            self.context.feedback.log.error(&format!("AUDIO_ERROR  | warmup after switch failed: {error}"));
        }
    }

    /// Returns whether the microphone has changed.
    fn adopt_choice(&self) -> bool {
        let Some(chosen) = self.new_choice() else { return false };
        let feedback = &self.context.feedback;
        if let Err(error) = self.audio.set_device(chosen.clone()) {
            // It does not count as used, so that the user can try the same choice again.
            feedback.log.error(&format!("AUDIO_ERROR  | microphone switch failed: {error}"));
            return false;
        }
        lock(&self.state).in_use = chosen;
        let label = self.audio.device_label();
        feedback.log.info(&format!("AUDIO_INPUT  | switched to {label}"));
        feedback.console.print(Color::Cyan, &format!("Microphone switched: {label}"));
        let popup = Notification::success("Microphone Switched", "Voice input now records from this device.");
        feedback.notifier.show(popup.with_subject("Input", label));
        true
    }

    /// `None` when the right microphone is in use already, or when none is needed any more.
    fn new_choice(&self) -> Option<DeviceReference> {
        let state = lock(&self.state);
        let chosen = resolve(state.remembered.as_deref(), &self.configured);
        (chosen != state.in_use && !self.context.stopping.is_stopped()).then_some(chosen)
    }

    /// Tells the user about a driver that does not answer. What another error means is up to the caller.
    fn warm_up(&self) -> Result<(), String> {
        let result = self.audio.warm_up();
        if self.context.stopping.is_stopped() {
            // Whatever has gone wrong now is only the end of the program.
            return Ok(());
        }
        let Feedback { log, console, notifier, .. } = &self.context.feedback;
        match result {
            Ok(info) => {
                log.info(&format!("AUDIO_INPUT  | {}", info.description));
                console.print(Color::Cyan, &format!("Microphone ready: {}", info.description));
                Ok(())
            }
            Err(StartError::TimedOut) => {
                let limit = format!("{:.1}s", WARM_UP_LIMIT.as_secs_f64());
                log.warning(&format!("AUDIO_WARN   | warmup timed out after {limit}; continuing startup"));
                let what = format!("Microphone warmup timed out after {limit}; continuing.");
                console.print(Color::Yellow, &what);
                let message = "Startup continued, but the selected microphone may be slow or unavailable.";
                let popup = Notification::failure("Microphone Warmup Timed Out", message);
                notifier.show(popup.with_subject("Input", self.audio.device_label()));
                Ok(())
            }
            Err(StartError::Failed(reason)) => Err(reason),
        }
    }
}

fn report_unreadable_file(context: &Context, error: &io::Error) {
    let error = error_text(error);
    context.feedback.log.warning(&format!("AUDIO_WARN   | override read failed: {error}"));
    context.program_log.line(&format!("Could not read microphone override: {error}"));
}

/// What the menu marks for the content of the file.
fn choice(remembered: Option<&str>) -> MicrophoneChoice {
    match remembered {
        None => MicrophoneChoice::FromConfig,
        Some(name) if DeviceReference::parse(name) == DeviceReference::SystemDefault => {
            MicrophoneChoice::SystemDefault
        }
        Some(name) => MicrophoneChoice::Named(name.to_owned()),
    }
}

/// The file beats the configuration, also when it names the system default.
fn resolve(remembered: Option<&str>, configured: &DeviceReference) -> DeviceReference {
    remembered.map_or_else(|| configured.clone(), DeviceReference::parse)
}
