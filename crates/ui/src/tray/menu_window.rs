//! Shows the menu of the icon.

use std::{io, ptr};

use tool_os::windows::{Window, WindowHandler, WindowSpec, check};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HMENU, HWND_MESSAGE, PostMessageW, SM_MENUDROPALIGNMENT, SendMessageW,
    SetForegroundWindow, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    WM_APP, WM_COMMAND, WM_NULL,
};

const OPEN_MENU: u32 = WM_APP;

/// An invisible window whose only task is to wait for the choice of the user.
///
/// Until then its handler is busy. The control window stays free, so that popups, the level meter and
/// the commands of other threads do not wait as well.
pub(crate) struct MenuWindow {
    window: Window,
}

impl MenuWindow {
    pub(crate) fn new(menu: HMENU) -> io::Result<Self> {
        let spec = WindowSpec { class_name: "WhisperToolMenu", owner: HWND_MESSAGE, ..WindowSpec::default() };
        Ok(Self { window: Window::create(&spec, MenuTracker { menu })? })
    }

    /// Returns at once. `owner` receives the number of the chosen item with `WM_COMMAND`.
    ///
    /// `position` is where the taskbar wants the menu to be: two 16-bit numbers.
    pub(crate) fn open(&self, owner: HWND, position: WPARAM) -> io::Result<()> {
        // SAFETY: the window is ours, and the message carries numbers only.
        check(unsafe { PostMessageW(self.window.handle(), OPEN_MENU, owner as WPARAM, position as LPARAM) })
    }
}

struct MenuTracker {
    menu: HMENU,
}

impl WindowHandler for MenuTracker {
    fn handle(&mut self, _: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if message != OPEN_MENU {
            return None;
        }
        let owner = wparam as HWND;
        let item = wait_for_choice(self.menu, owner, coordinates(lparam));
        // SAFETY: the message carries a number only. Sent and not posted, it arrives before the list of
        // microphones can change.
        unsafe { SendMessageW(owner, WM_COMMAND, item, 0) };
        Some(0)
    }
}

fn wait_for_choice(menu: HMENU, owner: HWND, (x, y): (i32, i32)) -> usize {
    // SAFETY: the menu lives as long as its window, and the functions refuse a window that is gone.
    unsafe {
        let alignment = match GetSystemMetrics(SM_MENUDROPALIGNMENT) {
            0 => TPM_LEFTALIGN,
            _ => TPM_RIGHTALIGN,
        };
        let flags = alignment | TPM_RIGHTBUTTON | TPM_RETURNCMD;
        // Otherwise a click next to the menu does not close it.
        SetForegroundWindow(owner);
        // 0 stands for a menu without a choice. Windows does not tell whether an error was the reason.
        let item = TrackPopupMenuEx(menu, flags, x, y, owner, ptr::null());
        // Otherwise the next menu can disappear as soon as it opens.
        PostMessageW(owner, WM_NULL, 0, 0);
        item as usize
    }
}

/// Monitors to the left of the main one or above it have negative coordinates.
fn coordinates(position: LPARAM) -> (i32, i32) {
    let (x, y) = (position as i16, (position >> 16) as i16);
    (x.into(), y.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_have_a_sign() {
        assert_eq!(coordinates(0x0438_0780), (1920, 1080));
        assert_eq!(coordinates(0xFFFE_FFFF), (-1, -2));
    }
}
