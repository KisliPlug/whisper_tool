//! Putting recognized text into the window that the user works in.

use crate::config::InsertMode;

/// What the user has set for it.
#[derive(Clone, Debug)]
pub struct InsertOptions {
    pub mode: InsertMode,
    /// `shift_insert`, `ctrl_v` or `ctrl_shift_v`.
    pub paste_hotkey: String,
}

/// A window of another program. Only the system can tell what the number means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowId(pub isize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    /// The text has been sent to the window. Whether the window accepts it cannot be known.
    Sent,
    /// The text is on the clipboard only.
    CopiedOnly(NotSent),
    /// The text is not even on the clipboard.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSent {
    /// The window is gone or does not come to the front. Pasting would hit another one.
    TargetLost,
    /// The system refused the key strokes.
    Rejected { last_error: u32 },
    /// The external tool that sends key strokes is missing or has failed.
    ToolFailed(String),
}

pub trait TextOutput: Send + Sync {
    /// Remembers the window in use. Call it when the key goes down, before anything else happens.
    fn capture_target(&self) -> Option<WindowId>;

    /// Copies the text and sends it to the window. Returns when that is done.
    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome;

    /// Prepares the end of the program: keys that belong together are released, nothing more is typed, and
    /// later texts are refused. Waits at most 1 s.
    fn stop(&self) {}
}
