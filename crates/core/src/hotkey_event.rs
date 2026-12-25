//! Key presses that start an action.

/// How a key is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Something happens for as long as the key is down.
    Hold,
    /// Something happens once per press.
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Start of a `Hold`.
    Press,
    /// End of a `Hold`.
    Release,
    /// One press of a `Toggle`.
    Tap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyEvent {
    /// The number that was returned when the key was bound.
    pub binding: usize,
    pub edge: Edge,
}
