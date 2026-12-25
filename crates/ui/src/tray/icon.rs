//! The icon in the notification area of the taskbar.

use std::time::Duration;
use std::{io, ptr};

use tool_core::tray::{BalloonKind, TrayStatus};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};

use super::dot_icon::DotIcon;
use super::status::{dot_color, tooltip};
use crate::messages::ICON_EVENT;
use crate::timer;

/// Tests replace it, so that no icon appears on the desktop of the person who runs them.
pub(crate) trait NotificationArea {
    /// `message` is one of the `NIM_` constants.
    fn notify(&self, message: u32, icon: &NOTIFYICONDATAW) -> io::Result<()>;
}

pub(crate) struct Taskbar;

impl NotificationArea for Taskbar {
    fn notify(&self, message: u32, icon: &NOTIFYICONDATAW) -> io::Result<()> {
        // SAFETY: the structure is complete, its size included.
        if unsafe { Shell_NotifyIconW(message, icon) } == 0 {
            // Windows does not say more.
            return Err(io::Error::other("the taskbar does not accept the icon"));
        }
        Ok(())
    }
}

/// How long a busy taskbar is left alone. Each question to it can take some seconds, and popups wait as well.
const PAUSE: Duration = Duration::from_secs(5);

/// Dropping it removes the icon.
pub(crate) struct TrayIcon {
    area: Box<dyn NotificationArea>,
    window: HWND,
    status: TrayStatus,
    dot: DotIcon,
    /// Whether the taskbar has the icon and reports its events as [`ICON_EVENT`] needs them. Otherwise a right
    /// click does nothing.
    is_complete: bool,
}

impl TrayIcon {
    /// The icon appears with [`TrayIcon::add_to`].
    pub(crate) fn new(area: Box<dyn NotificationArea>, status: TrayStatus) -> io::Result<Self> {
        Ok(Self { area, window: ptr::null_mut(), status, dot: dot(status)?, is_complete: false })
    }

    /// From now on `window` receives an [`ICON_EVENT`] for everything that the user does with the icon.
    pub(crate) fn add_to(&mut self, window: HWND) -> io::Result<()> {
        self.window = window;
        self.add_again()
    }

    /// A new taskbar knows nothing about the icons of the former one.
    pub(crate) fn add_again(&mut self) -> io::Result<()> {
        self.is_complete = false;
        self.update(&self.describe())
    }

    /// For the timer that starts with a failure. The failure itself has been reported then.
    pub(crate) fn try_again(&mut self) -> io::Result<()> {
        match self.update(&self.describe()) {
            Ok(()) => timer::stop(self.window),
            Err(_) => Ok(()),
        }
    }

    pub(crate) fn set_status(&mut self, status: TrayStatus) -> io::Result<()> {
        self.dot = dot(status)?;
        self.status = status;
        self.update(&self.describe())
    }

    pub(crate) fn show_balloon(&mut self, title: &str, text: &str, kind: BalloonKind) -> io::Result<()> {
        let mut icon = self.describe();
        icon.uFlags |= NIF_INFO;
        copy_text(&mut icon.szInfoTitle, title);
        copy_text(&mut icon.szInfo, text);
        icon.dwInfoFlags = match kind {
            BalloonKind::Info => NIIF_INFO,
            BalloonKind::Warning => NIIF_WARNING,
            BalloonKind::Error => NIIF_ERROR,
        };
        self.update(&icon)
    }

    fn describe(&self) -> NOTIFYICONDATAW {
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: ICON_EVENT,
            hIcon: self.dot.handle(),
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..NOTIFYICONDATAW::default()
        };
        copy_text(&mut icon.szTip, &tooltip(self.status));
        icon
    }

    /// Without the timer the icon could stay away for hours, until the status changes.
    fn update(&mut self, icon: &NOTIFYICONDATAW) -> io::Result<()> {
        self.hand_over(icon).or_else(|error| timer::start(self.window, PAUSE).and(Err(error)))
    }

    /// Tells the taskbar what it does not know yet. A busy taskbar can have done less than it was told, and also
    /// more than it has confirmed.
    fn hand_over(&mut self, icon: &NOTIFYICONDATAW) -> io::Result<()> {
        if self.area.notify(NIM_MODIFY, icon).is_err() {
            self.is_complete = false;
            self.area.notify(NIM_ADD, icon)?;
        }
        if !self.is_complete {
            self.area.notify(NIM_SETVERSION, icon)?;
            self.is_complete = true;
        }
        Ok(())
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        // It fails when there is no taskbar, and then there is no icon either.
        let _ = self.area.notify(NIM_DELETE, &self.describe());
    }
}

fn dot(status: TrayStatus) -> io::Result<DotIcon> {
    // SAFETY: the function only reads a setting.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    DotIcon::new(size, dot_color(status))
}

/// Leaves out what does not fit. The field is empty before, and its last unit stays zero.
fn copy_text(field: &mut [u16], text: &str) {
    let mut length = 0;
    for character in text.chars() {
        let end = length + character.len_utf16();
        if end >= field.len() {
            break;
        }
        character.encode_utf16(&mut field[length..end]);
        length = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeTaskbar;
    use crate::inspection::field_text;

    fn icon(taskbar: &FakeTaskbar) -> TrayIcon {
        let mut icon = TrayIcon::new(Box::new(taskbar.clone()), TrayStatus::Starting).unwrap();
        icon.add_to(ptr::null_mut()).unwrap();
        icon
    }

    #[test]
    fn the_icon_follows_the_status_and_disappears_at_the_end() {
        let taskbar = FakeTaskbar::default();
        let mut icon = icon(&taskbar);
        icon.set_status(TrayStatus::Running { process_id: 4242 }).unwrap();
        drop(icon);
        let expected =
            [r#"add "Whisper: starting...""#, "version 4", r#"modify "Whisper: running pid 4242""#, "delete"];
        assert_eq!(taskbar.take_log(), expected);
    }

    #[test]
    fn an_icon_that_the_taskbar_does_not_know_is_added() {
        let taskbar = FakeTaskbar::default();
        let mut icon = icon(&taskbar);
        taskbar.take_log();
        taskbar.forget_icon();
        icon.set_status(TrayStatus::Failed).unwrap();
        assert_eq!(taskbar.take_log(), [r#"add "Whisper: failed""#, "version 4"]);
        taskbar.forget_icon();
        icon.show_balloon("Whisper", "Restarting...", BalloonKind::Info).unwrap();
        assert_eq!(taskbar.take_log(), [r#"add balloon 1 "Whisper" "Restarting...""#, "version 4"]);
    }

    #[test]
    fn balloons_have_three_kinds() {
        let taskbar = FakeTaskbar::default();
        let mut icon = icon(&taskbar);
        taskbar.take_log();
        for kind in [BalloonKind::Info, BalloonKind::Warning, BalloonKind::Error] {
            icon.show_balloon("a", "b", kind).unwrap();
        }
        let expected = [1, 2, 3].map(|kind| format!(r#"modify balloon {kind} "a" "b""#));
        assert_eq!(taskbar.take_log(), expected);
    }

    #[test]
    fn long_texts_are_cut_between_characters() {
        let cut = |length: usize, text: &str| {
            let mut field = vec![0; length];
            copy_text(&mut field, text);
            field_text(&field)
        };
        assert_eq!(cut(4, "abc"), "abc");
        assert_eq!(cut(4, "abcd"), "abc");
        assert_eq!(cut(4, "ab\u{1f3a4}"), "ab");
        assert_eq!(cut(5, "ab\u{1f3a4}"), "ab\u{1f3a4}");
    }
}
