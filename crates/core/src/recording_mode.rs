//! What the user records speech for.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingMode {
    /// Dictation: the text is pasted into the window in use.
    Voice,
    /// A spoken command such as `task kill notepad`.
    Command,
}
