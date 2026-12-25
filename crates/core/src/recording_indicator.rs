//! The sign on the screen that a recording is running.

use crate::recording_mode::RecordingMode;

/// Neither call makes the caller wait.
pub trait RecordingIndicator: Send + Sync {
    fn show(&self, mode: RecordingMode, device_label: Option<&str>);

    fn hide(&self);
}
