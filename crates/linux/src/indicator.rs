//! The place of the recording indicator, which this system does not have yet.

use tool_core::recording_indicator::RecordingIndicator;
use tool_core::recording_mode::RecordingMode;

/// Shows nothing. The cues tell when a recording starts and ends.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoIndicator;

impl RecordingIndicator for NoIndicator {
    fn show(&self, _: RecordingMode, _: Option<&str>) {}

    fn hide(&self) {}
}
