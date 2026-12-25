//! What the worker is told to do.

use crate::shot::ShotMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    TakeScreenshot(ShotMode),
    /// Say that it is not possible, because a recording is running.
    RefuseScreenshot(ShotMode),
    StartRecording,
    FinishRecording,
    /// The recording with this number has ended by itself.
    RecordingEnded(u32),
    /// End a running recording and the worker.
    Shutdown,
}
