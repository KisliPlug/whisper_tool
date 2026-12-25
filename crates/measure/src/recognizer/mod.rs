//! Programs that turn recordings into text.

mod application;
mod other_program;

use serde::Serialize;

use crate::corpus::Clip;

pub use application::Application;
pub use other_program::OtherProgram;

pub trait Recognizer {
    /// Returns when the text is there. An error ends the measurement.
    fn transcribe(&mut self, clip: &Clip) -> Result<String, String>;

    /// Complete after the first recording.
    fn facts(&self) -> Facts;
}

/// What has been measured.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Facts {
    /// The model and what belongs to it.
    pub engine: Option<String>,
    /// Where it runs, for example `cuda`.
    pub device: Option<String>,
    /// How long it took until the first recording could be recognized.
    pub load_ms: f64,
}
