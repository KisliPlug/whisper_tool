//! The trigger socket, text insertion, clipboard, focus lock, sounds and notifications on Linux.
//!
//! The desktop is reached through external tools such as `wl-copy` and `hyprctl`. Whatever only needs
//! those also compiles on other systems, where scripted tools take their place in the tests.

mod active_window;
mod clipboard;
mod cues;
mod focus_lock;
mod focus_reports;
mod indicator;
mod insertion;
mod notifications;
mod process_table;
mod processes;
mod screenshot;
mod signals;
mod tones;
mod tool_call;
pub mod trigger;

pub use active_window::ActiveWindow;
pub use clipboard::{DisplayServer, SystemClipboard};
pub use cues::CueThread;
pub use focus_lock::{CompositorFocusGuard, focus_guard};
pub use indicator::NoIndicator;
pub use insertion::{ClipboardPaste, text_output};
pub use notifications::{DesktopNotifier, notifier};
pub use processes::{NamedProcessKiller, process_killer};
pub use screenshot::{SlurpAndGrim, screenshot_source};
