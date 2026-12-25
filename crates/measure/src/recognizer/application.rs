//! The recognition of the installed application, with its settings.

use std::env;
use std::path::Path;
use std::sync::Arc;

use tool_core::config;
use tool_core::speech::{
    EngineEvent, EngineLauncher, LanguageRequest, LoadReport, SAMPLE_RATE, SpeechEngine,
};
use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;
use whisper_tool::folders::Folders;
use whisper_tool::http::HttpClient;
use whisper_tool::recognition;

use super::{Facts, Recognizer};
use crate::corpus::{Category, Clip};
use crate::wave;

pub struct Application {
    engine: Arc<dyn SpeechEngine>,
    report: LoadReport,
    command_language: LanguageRequest,
    /// The application drops shorter recordings. In seconds.
    min_duration: f64,
}

impl Application {
    /// Returns when the model is loaded. `config` replaces the `config.yaml` of the installation.
    pub fn start(config: Option<&Path>) -> Result<Self, String> {
        let program = env::current_exe().map_err(|error| error_text(&error))?;
        let folders = Folders::find(&program, |name| env::var_os(name));
        let config = folders.config(config).map_err(|error| error_text(&error))?;
        let settings = config::load(&config).map_err(|error| error.to_string())?;
        let launcher = recognition::launcher(&folders, &settings, Arc::new(HttpClient::new()));
        let loaded = launcher.and_then(|launcher| launcher.launch(&StopSwitch::new(), Arc::new(tell)));
        let loaded = loaded.map_err(|failure| failure.to_string())?;
        Ok(Self {
            engine: loaded.engine,
            report: loaded.report,
            command_language: settings.command_language,
            min_duration: settings.min_duration,
        })
    }
}

/// Loading takes a while, and with a download many minutes.
fn tell(event: EngineEvent) {
    match event {
        EngineEvent::Downloading { file, done, total } if done == total => eprintln!("{file} is complete"),
        EngineEvent::Downloading { .. } => {}
        event => eprintln!("{event:?}"),
    }
}

impl Recognizer for Application {
    fn transcribe(&mut self, clip: &Clip) -> Result<String, String> {
        let samples = wave::read(&clip.audio)?;
        if samples.len() as f64 / f64::from(SAMPLE_RATE) < self.min_duration {
            return Err(format!("{} is shorter than min_duration in the configuration", clip.id));
        }
        let language = match clip.category {
            Category::Command => &self.command_language,
            _ => &LanguageRequest::Configured,
        };
        let transcript = self.engine.transcribe(&samples, language);
        transcript.map(|transcript| transcript.text).map_err(|error| format!("{}: {error}", clip.id))
    }

    fn facts(&self) -> Facts {
        Facts {
            engine: Some(format!("{} {}", self.report.model, self.report.compute)),
            device: Some(self.report.device.name().to_owned()),
            load_ms: (self.report.load + self.report.warm_up).as_secs_f64() * 1000.0,
        }
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        self.engine.stop();
    }
}
