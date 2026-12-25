//! A folder with model files, and the client that uses it.

use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;
use tool_core::speech::{
    EngineEvent, EngineLauncher, EngineListener, LanguageRequest, LoadReport, LoadedEngine, SpeechEngine,
    StartFailure,
};
use tool_core::stop_switch::StopSwitch;
use tool_speech::models::{ModelSource, ModelStore};
use tool_speech::protocol::{FailureKind, Startup};
use tool_speech::{EngineOptions, EngineProcessLauncher, EnginePrograms};

use crate::scripted_engine::Step;

const ERROR_LOG: &str = "errors.log";

/// The process is ready, after 1.5 s of loading and 0.25 s of warming up.
pub(crate) fn ready() -> Step {
    say(&Startup::Ready { load_seconds: 1.5, warm_up_seconds: 0.25 })
}

pub(crate) fn not_ready(kind: FailureKind, message: &str) -> Step {
    say(&Startup::Failed { kind, message: message.to_owned() })
}

pub(crate) fn say(message: &impl serde::Serialize) -> Step {
    Step::Say(serde_json::to_string(message).unwrap())
}

struct NoNetwork;

impl ModelSource for NoNetwork {
    fn download(
        &self,
        _address: &str,
        _output: &mut dyn Write,
        _on_progress: &mut dyn FnMut(u64, u64),
        _stop: &StopSwitch,
    ) -> Result<(), String> {
        Err("no network".to_owned())
    }
}

/// When it is dropped it waits for the end of all processes, so none may be forgotten by the client.
pub(crate) struct Fixture {
    folder: TempDir,
    pub(crate) options: EngineOptions,
}

impl Fixture {
    /// Takes one script for each start. The model is a file of the user, and the device the processor.
    pub(crate) fn new(scripts: &[Vec<Step>]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        // The client looks at the size of this file. JSON may end with any number of spaces.
        let mut silence_model = serde_json::to_vec(scripts).unwrap();
        silence_model.resize(885_098, b' ');
        fs::write(folder.path().join("ggml-silero-v6.2.0.bin"), silence_model).unwrap();
        let model = folder.path().join("own.bin");
        fs::write(&model, "weights").unwrap();
        let program = env::current_exe().unwrap();
        let options = EngineOptions {
            programs: EnginePrograms { cuda: Some(program.clone()), cpu: program },
            model: model.to_str().unwrap().to_owned(),
            device: "cpu".to_owned(),
            compute_type: "float16".to_owned(),
            beam_size: 3,
            language: None,
            allowed_languages: vec!["ru".to_owned(), "en".to_owned()],
            command_language: LanguageRequest::Configured,
            error_log: Some(folder.path().join(ERROR_LOG)),
        };
        Self { folder, options }
    }

    /// Uses the published model `tiny`. Its files have the right size and no content.
    pub(crate) fn with_tiny_model(mut self, files: &[(&str, u64)]) -> Self {
        self.options.model = "tiny".to_owned();
        for (name, bytes) in files {
            File::create(self.path(name)).unwrap().set_len(*bytes).unwrap();
        }
        self
    }

    pub(crate) fn on_device(mut self, device: &str) -> Self {
        self.options.device = device.to_owned();
        self
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub(crate) fn error_log(&self) -> String {
        fs::read_to_string(self.path(ERROR_LOG)).unwrap_or_default()
    }

    /// Waits until a process has complained about something.
    pub(crate) fn wait_for_complaint(&self) {
        while self.error_log().is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub(crate) fn starts(&self) -> usize {
        (1..).take_while(|number| self.path(&format!("start-{number}")).exists()).count()
    }

    pub(crate) fn launch(
        &self,
        stop: &StopSwitch,
        listener: EngineListener,
    ) -> Result<LoadedEngine, StartFailure> {
        let store = ModelStore::new(self.folder.path().to_owned(), Arc::new(NoNetwork));
        EngineProcessLauncher::new(self.options.clone(), store)?.launch(stop, listener)
    }

    pub(crate) fn start(&self) -> Running {
        let (listener, events) = recorder();
        let LoadedEngine { engine, report } = self.launch(&StopSwitch::new(), listener).unwrap();
        Running { engine, report, events }
    }

    /// For a start that has to fail. Returns also what has been told before.
    pub(crate) fn fail(&self) -> (StartFailure, Vec<EngineEvent>) {
        let (listener, events) = recorder();
        let failure = self.launch(&StopSwitch::new(), listener).err().unwrap();
        (failure, events.iter().collect())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for number in 1..=self.starts() {
            // The process holds a lock on the file.
            File::open(self.path(&format!("start-{number}"))).and_then(|file| file.lock()).unwrap();
        }
    }
}

/// The receiver comes to its end when the client has dropped the listener.
pub(crate) fn recorder() -> (EngineListener, Receiver<EngineEvent>) {
    let (sender, events) = mpsc::channel();
    // A test that has seen enough does not listen any more.
    (Arc::new(move |event| drop(sender.send(event))), events)
}

pub(crate) struct Running {
    pub(crate) engine: Arc<dyn SpeechEngine>,
    pub(crate) report: LoadReport,
    pub(crate) events: Receiver<EngineEvent>,
}

impl Running {
    /// The text of the answer, or the reason why there is none.
    pub(crate) fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        let result = self.engine.transcribe(samples, &LanguageRequest::Configured);
        result.map(|transcript| transcript.text).map_err(|error| error.0)
    }

    /// Stops the engine. Returns all events that have not been taken yet.
    pub(crate) fn stop(self) -> Vec<EngineEvent> {
        self.engine.stop();
        drop(self.engine);
        self.events.iter().collect()
    }
}
