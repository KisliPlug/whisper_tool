//! The client of the recognition process.
//!
//! A crash of the recognition or of a graphics driver costs one phrase and not the application, because
//! the recognition has a process of its own. This module starts it, talks to it and starts it again.

mod connection;
mod engine;
mod launcher;
mod loading;
mod process;
mod restart_budget;
mod settings;
mod supervisor;

use std::path::PathBuf;

pub use launcher::EngineProcessLauncher;
use tool_core::speech::LanguageRequest;

/// The values of `config.yaml`, not checked yet, and what belongs to the installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineOptions {
    pub programs: EnginePrograms,
    /// Name of a model, or the path of a `.bin` file.
    pub model: String,
    /// `auto`, `cuda` or `cpu`.
    pub device: String,
    /// `float16`, `float32`, `int8` or `int8_float16`.
    pub compute_type: String,
    pub beam_size: u32,
    /// A code such as `ru`. `None` chooses among the allowed languages.
    pub language: Option<String>,
    /// Without an entry every language is allowed.
    pub allowed_languages: Vec<String>,
    /// What voice commands will ask for. It is known before the first one, so a wrong code is an error now.
    pub command_language: LanguageRequest,
    /// Takes the error output of the process. Without a file it goes where our own goes.
    pub error_log: Option<PathBuf>,
}

/// Two builds of the same program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnginePrograms {
    /// `None` when it is not installed.
    pub cuda: Option<PathBuf>,
    pub cpu: PathBuf,
}
