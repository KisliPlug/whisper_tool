//! Creates the services that the runtime asks for.

use std::env;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

use tool_audio::{AudioService, OverrideChange, OverrideFile};
use tool_core::activity_log::ActivityLog;
use tool_core::audio_input::AudioInput;
use tool_core::clipboard::Clipboard;
use tool_core::clock::WallClock;
use tool_core::config::Settings;
use tool_core::cue::CuePlayer;
use tool_core::device_reference::DeviceReference;
use tool_core::focus_guard::FocusGuard;
use tool_core::input_level::InputLevel;
use tool_core::insertion::TextOutput;
use tool_core::notification::Notifier;
use tool_core::process_target::ProcessKiller;
use tool_core::screen::{ScreenControl, ScreenError};
use tool_core::speech::{EngineLauncher, StartFailure};
use tool_editor::ExternalEditor;
use tool_screen::{ScreenPorts, ScreenService};
use whisper_tool::cli::restart_arguments;
use whisper_tool::endpoints::EndpointMonitor;
use whisper_tool::folders::Folders;
use whisper_tool::http::HttpClient;
use whisper_tool::runtime::platform::{EndCall, KeySource, MicrophoneChange, MicrophoneFile, Platform};
use whisper_tool::{options, recognition};

use crate::host::Desktop;
use crate::launch::Place;
use crate::system::{self, SystemClipboard};

/// What the services tell the user, and when.
#[derive(Clone)]
pub(crate) struct Channels {
    pub(crate) log: Arc<dyn ActivityLog>,
    pub(crate) notifier: Arc<dyn Notifier>,
    pub(crate) cues: Arc<dyn CuePlayer>,
    pub(crate) clock: Arc<dyn WallClock>,
    pub(crate) level: Arc<InputLevel>,
}

/// The real services of this computer.
pub(crate) struct SystemPlatform {
    folders: Folders,
    /// The next copy of the program gets the same one.
    config: PathBuf,
    channels: Channels,
    desktop: Desktop,
    clipboard: Arc<SystemClipboard>,
    http: Arc<HttpClient>,
}

impl SystemPlatform {
    pub(crate) fn new(place: Place, channels: Channels, desktop: Desktop) -> Self {
        let Place { folders, config } = place;
        Self {
            folders,
            config,
            channels,
            desktop,
            clipboard: Arc::new(SystemClipboard::new()),
            http: Arc::new(HttpClient::new()),
        }
    }

    fn log(&self) -> Arc<dyn ActivityLog> {
        Arc::clone(&self.channels.log)
    }
}

impl Platform for SystemPlatform {
    fn keys(&self, settings: &Settings) -> Box<dyn KeySource> {
        self.desktop.keys(&options::insertion(settings), self.log())
    }

    fn text_output(&self, settings: &Settings) -> Result<Arc<dyn TextOutput>, String> {
        let clipboard = Arc::clone(&self.clipboard);
        system::text_output(options::insertion(settings), clipboard, self.log()).map(Arc::from)
    }

    fn clipboard(&self) -> Arc<dyn Clipboard> {
        Arc::<SystemClipboard>::clone(&self.clipboard)
    }

    fn focus_guard(&self) -> Box<dyn FocusGuard> {
        system::focus_guard(self.log())
    }

    fn process_killer(&self) -> Arc<dyn ProcessKiller> {
        self.desktop.process_killer(&self.folders.installation)
    }

    fn microphone_file(&self) -> Box<dyn MicrophoneFile> {
        Box::new(ChosenMicrophone(OverrideFile::new(self.folders.microphone_file.clone())))
    }

    fn audio(&self, settings: &Settings, device: DeviceReference) -> Arc<dyn AudioInput> {
        let options = options::audio(settings, device);
        Arc::new(AudioService::new(options, Arc::clone(&self.channels.level), self.log()))
    }

    fn engine_launcher(&self, settings: &Settings) -> Result<Box<dyn EngineLauncher>, StartFailure> {
        let launcher = recognition::launcher(&self.folders, settings, Arc::clone(&self.http))?;
        Ok(Box::new(launcher))
    }

    fn screen(&self, settings: &Settings) -> Result<Arc<dyn ScreenControl>, ScreenError> {
        let options = options::screen(settings, self.folders.ffmpeg());
        let Channels { log, notifier, cues, clock, level: _ } = self.channels.clone();
        let ports = ScreenPorts {
            editor: Arc::new(ExternalEditor::new(self.folders.picture_editor(), &log)),
            clipboard: self.clipboard(),
            screenshots: self.desktop.screenshots(self.log()),
            video: self.desktop.video(),
            log,
            notifier,
            cues,
            clock,
        };
        Ok(Arc::new(ScreenService::start(options, ports)?))
    }

    fn endpoint_monitor(&self, settings: &Settings) -> io::Result<EndCall> {
        let probe = Arc::<HttpClient>::clone(&self.http);
        let notifier = Arc::clone(&self.channels.notifier);
        let path = settings.endpoint_monitor_path.clone();
        let monitor = EndpointMonitor::start(path, probe, notifier, self.log())?;
        Ok(Box::new(move || monitor.stop()))
    }

    fn restart(&self) -> io::Result<()> {
        Command::new(env::current_exe()?)
            .args(restart_arguments(&self.config))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
    }
}

struct ChosenMicrophone(OverrideFile);

impl MicrophoneFile for ChosenMicrophone {
    fn poll_change(&mut self) -> io::Result<Option<MicrophoneChange>> {
        let change = self.0.poll_change(Instant::now())?;
        Ok(change.map(|OverrideChange { microphone }| MicrophoneChange { microphone }))
    }

    fn write(&self, microphone: &str) -> io::Result<()> {
        self.0.write(microphone)
    }

    fn clear(&self) -> io::Result<()> {
        self.0.clear()
    }
}
