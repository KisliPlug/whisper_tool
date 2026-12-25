//! What can be wrong with the configuration, in words for the user.

use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{} cannot be read: {reason}", .path.display())]
    Unreadable { path: PathBuf, reason: io::Error },
    /// The text as a whole makes no sense.
    #[error("{}: {reason}", .path.display())]
    Malformed { path: PathBuf, reason: String },
    /// For example `sound_feedback: expected true or false, got "false"`.
    #[error("{key}: expected {expected}, got {found}")]
    WrongValue { key: String, expected: &'static str, found: String },
}
