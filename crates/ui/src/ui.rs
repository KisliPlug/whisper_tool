//! The handle through which the other threads use the user interface.

use std::sync::mpsc::Sender;

use tool_core::notification::{Notification, Notifier};
use tool_core::recording_indicator::RecordingIndicator;
use tool_core::recording_mode::RecordingMode;
use tool_core::tray::{BalloonKind, MicrophoneMenu, Tray, TrayStatus};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::messages::WAKE_UP;

pub(crate) enum UiCommand {
    ShowPopup(Notification),
    ShowIndicator { mode: RecordingMode, device_label: Option<String> },
    HideIndicator,
    SetStatus(TrayStatus),
    ShowBalloon { title: String, text: String, kind: BalloonKind },
    SetMicrophones(MicrophoneMenu),
    Quit,
}

/// Its calls only put a command into a queue. Commands are carried out in the order of the calls.
///
/// Without a user interface, that is after its end, the calls do nothing.
#[derive(Clone)]
pub struct Ui {
    commands: Sender<UiCommand>,
    /// The handle as a number, because a pointer could not go to another thread.
    control_window: usize,
}

impl Ui {
    pub(crate) fn new(commands: Sender<UiCommand>, control_window: HWND) -> Self {
        Self { commands, control_window: control_window as usize }
    }

    /// Closes all windows, removes the icon and lets [`UiThread::run`](crate::UiThread::run) return.
    pub fn quit(&self) {
        self.send(UiCommand::Quit);
    }

    fn send(&self, command: UiCommand) {
        if self.commands.send(command).is_err() {
            // The user interface has ended, and with it everything that could show something.
            return;
        }
        // Windows refuses the message only if the window is gone or if the thread has thousands of
        // messages before it, among them another one of this kind.
        // SAFETY: the message carries no pointers, and the function refuses a window that is gone.
        unsafe { PostMessageW(self.control_window as HWND, WAKE_UP, 0, 0) };
    }
}

impl Notifier for Ui {
    fn show(&self, notification: Notification) {
        self.send(UiCommand::ShowPopup(notification));
    }
}

impl RecordingIndicator for Ui {
    fn show(&self, mode: RecordingMode, device_label: Option<&str>) {
        self.send(UiCommand::ShowIndicator { mode, device_label: device_label.map(str::to_owned) });
    }

    fn hide(&self) {
        self.send(UiCommand::HideIndicator);
    }
}

impl Tray for Ui {
    fn set_status(&self, status: TrayStatus) {
        self.send(UiCommand::SetStatus(status));
    }

    fn balloon(&self, title: &str, text: &str, kind: BalloonKind) {
        self.send(UiCommand::ShowBalloon { title: title.to_owned(), text: text.to_owned(), kind });
    }

    fn set_microphones(&self, menu: MicrophoneMenu) {
        self.send(UiCommand::SetMicrophones(menu));
    }
}
