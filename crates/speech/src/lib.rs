//! Rules of the speech recognition, its model files and the client of the recognition process.

mod client;
pub mod language;
pub mod models;
pub mod protocol;
pub mod recognition;
pub mod speech_spans;

pub use client::{EngineOptions, EngineProcessLauncher, EnginePrograms};
