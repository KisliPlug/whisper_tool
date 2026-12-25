//! Hotkeys, text insertion, clipboard, focus lock, beeps and process control on Windows.
#![cfg(windows)]

mod clipboard;
mod cue_thread;
mod focus_lock;
pub mod hotkey;
mod insertion;
mod keyboard;
mod paste_keys;
mod processes;
#[cfg(test)]
mod recorded_system;
mod system_calls;

pub use clipboard::SystemClipboard;
pub use cue_thread::CueThread;
pub use focus_lock::focus_guard;
pub use insertion::text_output;
pub use processes::process_killer;
