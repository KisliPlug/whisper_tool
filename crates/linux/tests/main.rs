//! All tests of this package that need no program of their own. One program is linked once.

mod desktop;
mod replay;
mod scripts;

/// A file cannot be started while another thread is starting a process, which has it open for a moment.
#[cfg(target_os = "linux")]
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
