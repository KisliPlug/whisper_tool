//! Replays recorded behaviour. No window and no icon becomes visible.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

mod layout;
mod level_meter;
mod microphones;
mod pictures;
mod support;
mod tray;
