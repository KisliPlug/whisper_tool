//! Which key does what.

use std::sync::mpsc::Sender;

use tool_core::config::Settings;
use tool_core::hotkey_event::{HotkeyEvent, Mode};
use tool_core::recording_mode::RecordingMode;
use tool_core::screen::ScreenCommand;

use super::message::{Message, tell};
use super::platform::{KeyListener, KeySource};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    /// The key is held while speaking.
    Speak(RecordingMode),
    ToggleFocusLock,
    Screen(ScreenCommand),
}

/// The actions behind the numbers that the events of the keys carry.
pub(super) struct KeyActions(Vec<(usize, Action)>);

impl KeyActions {
    /// Reserves the keys of the configuration. The error names the setting that has to be changed.
    pub(super) fn bind(keys: &mut dyn KeySource, settings: &Settings) -> Result<Self, String> {
        let Settings { hotkey, command_hotkey, focus_lock_hotkey, screen, .. } = settings;
        let mut wishes = vec![
            ("hotkey", hotkey, Mode::Hold, Action::Speak(RecordingMode::Voice)),
            ("command_hotkey", command_hotkey, Mode::Hold, Action::Speak(RecordingMode::Command)),
            ("focus_lock_hotkey", focus_lock_hotkey, Mode::Toggle, Action::ToggleFocusLock),
        ];
        if screen.enabled {
            let video = Action::Screen(ScreenCommand::ToggleVideo);
            let screenshot = Action::Screen(ScreenCommand::TakeScreenshot);
            let editor = Action::Screen(ScreenCommand::EditScreenshot);
            wishes.extend([
                ("screen.video_hotkey", &screen.video_hotkey, Mode::Toggle, video),
                ("screen.screenshot_hotkey", &screen.screenshot_hotkey, Mode::Toggle, screenshot),
                ("screen.screenshot_edit_hotkey", &screen.screenshot_edit_hotkey, Mode::Toggle, editor),
            ]);
        }
        let mut actions = vec![];
        for (setting, key, mode, action) in wishes {
            let binding = keys.bind(key, mode).map_err(|error| format!("{setting}: {error}"))?;
            actions.push((binding, action));
        }
        Ok(Self(actions))
    }

    pub(super) fn action(&self, binding: usize) -> Option<Action> {
        self.0.iter().find(|(number, _)| *number == binding).map(|(_, action)| *action)
    }
}

/// Passes the keys on to the session thread, and tells it when no more will come.
pub(super) fn key_listener(session_thread: Sender<Message>) -> KeyListener {
    let messenger = KeyMessenger(session_thread);
    Box::new(move |event| messenger.pass_on(event))
}

struct KeyMessenger(Sender<Message>);

impl KeyMessenger {
    fn pass_on(&self, event: HotkeyEvent) {
        tell(&self.0, Message::Key(event));
    }
}

impl Drop for KeyMessenger {
    fn drop(&mut self) {
        tell(&self.0, Message::KeysEnded);
    }
}
