//! Turning recorded speech into text.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::stop_switch::StopSwitch;
use crate::text::is_space;

/// Recognition expects one channel with this many samples per second.
pub const SAMPLE_RATE: u32 = 16_000;

/// In which language a phrase is decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanguageRequest {
    /// The language of dictation: the one that the configuration names, or else the best of the allowed ones.
    Configured,
    /// The best of the allowed ones, even when the configuration names a language for dictation.
    Automatic,
    /// This language, whatever is spoken: a code such as `en`.
    Forced(String),
}

impl LanguageRequest {
    /// Reads a setting that takes a code, `auto` or nothing.
    pub fn parse(setting: &str) -> Self {
        let code = setting.trim_matches(is_space).to_lowercase();
        match code.as_str() {
            "" => Self::Configured,
            "auto" => Self::Automatic,
            _ => Self::Forced(code),
        }
    }

    /// The code, when a language is named.
    pub fn into_code(self) -> Option<String> {
        match self {
            Self::Forced(code) => Some(code),
            Self::Configured | Self::Automatic => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transcript {
    /// Empty when nothing has been recognized.
    pub text: String,
    pub language: Option<String>,
    /// How sure the language is, 0 to 1.
    pub probability: Option<f64>,
    /// Length of the speech that is left after silence has been cut out.
    pub speech_seconds: f64,
    pub timings: Timings,
}

/// Where the time went, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    pub silence_cutting: f64,
    /// Until the language was known. The model has heard the beginning by then, which the text needs as well.
    pub language_detection: f64,
    /// The rest, and everything when there was no choice of languages.
    pub decoding: f64,
}

/// The recognition has failed, in words for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecognitionError(pub String);

impl fmt::Display for RecognitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for RecognitionError {}

pub trait SpeechRecognizer: Send + Sync {
    /// Takes one channel at [`SAMPLE_RATE`]. Returns when the text is there.
    fn transcribe(&self, samples: &[f32], language: &LanguageRequest)
    -> Result<Transcript, RecognitionError>;
}

/// Where the recognition runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Cuda,
    Cpu,
}

impl Device {
    /// The word used in `config.yaml` and in the log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cuda => "cuda",
            Self::Cpu => "cpu",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadReport {
    /// Name from `config.yaml`.
    pub model: String,
    pub device: Device,
    /// Number format of the weights, for example `float16`.
    pub compute: String,
    pub load: Duration,
    pub warm_up: Duration,
}

/// News from the recognition while it starts or runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineEvent {
    Downloading {
        file: String,
        done: u64,
        total: u64,
    },
    Loading {
        model: String,
        device: Device,
        compute: String,
    },
    /// The graphics card cannot be used. The processor takes over.
    Fallback {
        reason: String,
    },
    /// The recognition has ended by itself. It will be started again.
    Crashed {
        reason: String,
    },
    Restarted(LoadReport),
    /// It has crashed too often and stays down.
    GaveUp {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartFailure {
    /// The switch has been used.
    Stopped,
    /// A setting makes no sense. Another device would not help.
    Invalid(String),
    Failed(String),
}

impl fmt::Display for StartFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stopped => formatter.write_str("stopped"),
            Self::Invalid(reason) | Self::Failed(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for StartFailure {}

pub trait SpeechEngine: SpeechRecognizer {
    /// Ends the recognition and every `transcribe` that waits for it. Waits at most 1 s.
    fn stop(&self);
}

pub type EngineListener = Arc<dyn Fn(EngineEvent) + Send + Sync>;

pub struct LoadedEngine {
    pub engine: Arc<dyn SpeechEngine>,
    pub report: LoadReport,
}

pub trait EngineLauncher: Send + Sync {
    /// Downloads the model if it is missing, loads it and warms it up. Returns when the first phrase
    /// can be recognized without delay. The switch ends the call from another thread.
    fn launch(&self, stop: &StopSwitch, listener: EngineListener) -> Result<LoadedEngine, StartFailure>;
}
