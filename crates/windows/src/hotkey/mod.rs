//! Keys that start an action, found by looking at the keyboard again and again.
//!
//! Windows offers two other ways, and both fail here. `RegisterHotKey` does not tell when a key comes up,
//! and it takes the key away from every other program. A keyboard hook delays each key stroke of the whole
//! system, and Windows removes it without notice when it once answers too late.

mod chord;
mod error;
mod modifiers;
mod names;
mod poller;
mod set;

pub use error::HotkeyError;
pub use poller::{HotkeyPoller, start_poller};
pub use set::HotkeySet;
