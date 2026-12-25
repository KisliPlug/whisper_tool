//! Popups, the recording indicator and the tray icon on Windows.
//!
//! [`UiThread`] owns everything that the user sees. The other threads talk to it through [`Ui`].
//!
//! The modules are public only for the tests that replay recorded cases.
#![cfg(windows)]

pub mod color;
mod control_window;
#[cfg(test)]
mod fakes;
#[cfg(test)]
mod inspection;
mod messages;
pub mod overlay;
mod report;
mod timer;
pub mod tray;
mod ui;
mod ui_thread;

pub use tray::menu::TrayPaths;
pub use ui::Ui;
pub use ui_thread::{UiOptions, UiThread};
