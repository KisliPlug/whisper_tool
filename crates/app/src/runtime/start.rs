//! From the settings to a program that only waits for its keys.

use std::sync::Arc;

use tool_core::config::Settings;
use tool_core::insertion::TextOutput;
use tool_core::screen::ScreenControl;
use tool_core::speech::{LoadReport, LoadedEngine, SpeechEngine, StartFailure};
use tool_core::text::quoted;
use tool_os::error_text;

use super::engine_news::EngineNews;
use super::focus_lock::FocusLock;
use super::keys::KeyActions;
use super::message::{Message, tell};
use super::microphone::Microphone;
use super::platform::KeySource;
use super::services::Service;
use super::{BannerCall, Context, ProgramFacts};
use crate::console::{BannerFacts, Color};

/// What is there before the model is loaded, so that a mistake in the configuration shows at once.
pub(super) struct Preparation {
    pub(super) settings: Settings,
    /// Nobody listens to them yet.
    pub(super) keys: Box<dyn KeySource>,
    pub(super) key_actions: KeyActions,
    pub(super) output: Arc<dyn TextOutput>,
    pub(super) microphone: Arc<Microphone>,
    pub(super) focus_lock: Arc<FocusLock>,
}

impl Preparation {
    pub(super) fn new(context: &Context, settings: Settings) -> Result<Self, String> {
        let platform = &context.platform;
        let mut keys = platform.keys(&settings);
        let key_actions = KeyActions::bind(&mut *keys, &settings)?;
        let output = platform.text_output(&settings)?;
        let microphone = Arc::new(Microphone::new(context, &settings));
        let focus_lock = Arc::new(FocusLock::new(platform.focus_guard(), &context.feedback));
        Ok(Self { settings, keys, key_actions, output, microphone, focus_lock })
    }
}

/// What the keys need besides the preparation.
pub(super) struct Loaded {
    pub(super) engine: Arc<dyn SpeechEngine>,
    /// `None` when screenshots and videos are switched off.
    pub(super) screen: Option<Arc<dyn ScreenControl>>,
}

/// The part of the start that takes time.
pub(super) struct Loading {
    pub(super) context: Context,
    pub(super) program: ProgramFacts,
    pub(super) settings: Settings,
    pub(super) microphone: Arc<Microphone>,
    pub(super) focus_lock: Arc<FocusLock>,
    pub(super) show_banner: BannerCall,
}

impl Loading {
    /// Can take minutes, when the model has to be downloaded.
    pub(super) fn run(self) -> Result<Loaded, StartFailure> {
        self.log_start();
        if self.settings.focus_lock_auto_enable {
            self.focus_lock.enable();
        }
        let (engine, report) = self.load_model()?;
        self.microphone.prepare();
        if self.context.stopping.is_stopped() {
            return Err(StartFailure::Stopped);
        }
        let screen = self.start_screen()?;
        self.start_endpoint_monitor();
        self.announce(&report);
        Ok(Loaded { engine, screen })
    }

    fn log_start(&self) {
        let ProgramFacts { version, system, backend, arguments, .. } = &self.program;
        let Settings { device, model_size, .. } = &self.settings;
        let arguments: Vec<_> = arguments.iter().map(|argument| quoted(argument)).collect();
        self.context.feedback.log.info(&format!(
            "BOOT         | version={version} platform={system} backend={backend} device={device} \
             model={model_size} argv=[{}]",
            arguments.join(", "),
        ));
    }

    fn load_model(&self) -> Result<(Arc<dyn SpeechEngine>, LoadReport), StartFailure> {
        let Settings { model_size, beam_size, .. } = &self.settings;
        let line = format!("Loading Whisper model '{model_size}'... (first run downloads ~1-3 GB)");
        self.context.feedback.console.print(Color::Yellow, &line);
        let news = Arc::new(EngineNews::new(&self.context, *beam_size));
        let launcher = self.context.platform.engine_launcher(&self.settings)?;
        let LoadedEngine { engine, report } = launcher.launch(&self.context.stopping, news.listener())?;
        self.hand_over(Service::Engine(Arc::clone(&engine)));
        news.report_ready(&report);
        Ok((engine, report))
    }

    fn start_screen(&self) -> Result<Option<Arc<dyn ScreenControl>>, StartFailure> {
        if !self.settings.screen.enabled {
            return Ok(None);
        }
        let screen = self.context.platform.screen(&self.settings);
        let screen = screen.map_err(|error| StartFailure::Failed(error.to_string()))?;
        self.hand_over(Service::Screen(Arc::clone(&screen)));
        Ok(Some(screen))
    }

    /// Nothing else depends on it, so its failure is no reason to give up.
    fn start_endpoint_monitor(&self) {
        match self.context.platform.endpoint_monitor(&self.settings) {
            Ok(end) => self.hand_over(Service::EndpointMonitor(end)),
            Err(error) => {
                let line = format!("ENDPOINTS    | monitor cannot start: {}", error_text(&error));
                self.context.feedback.log.error(&line);
            }
        }
    }

    /// Whoever ends the program has to know about the service at once, not only when the start is complete.
    fn hand_over(&self, service: Service) {
        tell(&self.context.messages, Message::Created(service));
    }

    fn announce(self, report: &LoadReport) {
        let microphone = self.microphone.audio().device_label();
        let facts = BannerFacts { settings: &self.settings, device: report.device, microphone: &microphone };
        (self.show_banner)(&facts);
        let Settings { hotkey, command_hotkey, focus_lock_hotkey, screen, .. } = &self.settings;
        let [video, shot, shot_edit] = if screen.enabled {
            [&screen.video_hotkey, &screen.screenshot_hotkey, &screen.screenshot_edit_hotkey]
                .map(String::as_str)
        } else {
            ["-"; 3]
        };
        self.context.feedback.log.info(&format!(
            "READY        | voice={hotkey} cmd={command_hotkey} focus={focus_lock_hotkey} \
             video={video} shot={shot} shot_edit={shot_edit}",
        ));
    }
}
