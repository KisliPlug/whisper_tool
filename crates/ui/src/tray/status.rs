//! How the icon and its menu describe the state of the program.

use tool_core::tray::TrayStatus;

use crate::color::Color;

const GREEN: Color = Color(0x2ecc71);
const YELLOW: Color = Color(0xf1c40f);
const RED: Color = Color(0xe74c3c);

pub fn tooltip(status: TrayStatus) -> String {
    match status {
        TrayStatus::Starting => "Whisper: starting...".to_owned(),
        TrayStatus::Running { process_id } => format!("Whisper: running pid {process_id}"),
        TrayStatus::Stopping => "Whisper: stopping".to_owned(),
        TrayStatus::Failed => "Whisper: failed".to_owned(),
    }
}

/// The first line of the menu.
pub fn menu_text(status: TrayStatus) -> String {
    match status {
        TrayStatus::Starting => "Status: starting".to_owned(),
        status => format!("Status: {}", tooltip(status)),
    }
}

pub fn dot_color(status: TrayStatus) -> Color {
    match status {
        TrayStatus::Running { .. } => GREEN,
        TrayStatus::Starting | TrayStatus::Stopping => YELLOW,
        TrayStatus::Failed => RED,
    }
}
