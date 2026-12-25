//! The window that has the focus, as Hyprland sees it.

use std::time::Duration;

use serde_json::Value;
use tool_core::insertion::WindowId;
use tool_os::command::CommandRunner;

use crate::tool_call::ToolCall;

const QUESTION: ToolCall<'static> =
    ToolCall { program: "hyprctl", arguments: &["activewindow", "-j"], timeout: Duration::from_secs(1) };

/// Window classes of terminals, in lower case. In a terminal Ctrl+V has another meaning, so these
/// programs paste with Ctrl+Shift+V.
const TERMINALS: [&str; 19] = [
    "alacritty",
    "com.mitchellh.ghostty",
    "foot",
    "footclient",
    "ghostty",
    "gnome-terminal",
    "io.elementary.terminal",
    "kitty",
    "konsole",
    "org.gnome.terminal",
    "org.kde.konsole",
    "org.wezfurlong.wezterm",
    "st",
    "st-256color",
    "terminator",
    "tilix",
    "urxvt",
    "wezterm",
    "xterm",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveWindow {
    /// `None` without Hyprland, and while no window has the focus.
    pub id: Option<WindowId>,
    /// The kind of program, for example `kitty`. Empty when it is not known.
    pub class: String,
}

impl ActiveWindow {
    /// Without an answer nothing is known about the window. That is normal under other compositors.
    pub fn query(commands: &dyn CommandRunner) -> Self {
        QUESTION.ask(commands).map_or_else(|_| Self::default(), |output| Self::read(&output.stdout))
    }

    fn read(answer: &[u8]) -> Self {
        // The title of the window is part of the answer and may be broken text.
        let window: Value = serde_json::from_str(&String::from_utf8_lossy(answer)).unwrap_or_default();
        let address = window["address"].as_str().and_then(|address| address.strip_prefix("0x"));
        Self {
            id: address.and_then(|digits| isize::from_str_radix(digits, 16).ok()).map(WindowId),
            class: window["class"].as_str().unwrap_or_default().to_owned(),
        }
    }

    pub fn is_terminal(&self) -> bool {
        TERMINALS.contains(&self.class.to_lowercase().as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_identifies_the_window() {
        let window = ActiveWindow::read(br#"{"address": "0x5f3c8a10", "class": "firefox"}"#);
        assert_eq!(window, ActiveWindow { id: Some(WindowId(0x5f3c_8a10)), class: "firefox".to_owned() });
        assert_eq!(ActiveWindow::read(b"{}"), ActiveWindow::default());
        assert_eq!(ActiveWindow::read(br#"{"address": "window", "class": null}"#), ActiveWindow::default());
    }
}
