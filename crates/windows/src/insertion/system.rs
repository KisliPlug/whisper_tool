//! Windows and desktops as the system sees them.

use std::ptr;

use tool_core::insertion::WindowId;
use tool_os::windows::text_until_zero;
use windows_sys::Win32::Foundation::{FALSE, HWND, TRUE};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_JOURNALPLAYBACK, DESKTOP_READOBJECTS, DESKTOP_SWITCHDESKTOP, DESKTOP_WRITEOBJECTS,
    GetThreadDesktop, GetUserObjectInformationW, HDESK, OpenInputDesktop, SetThreadDesktop, UOI_IO, UOI_NAME,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WM_NULL,
};

use super::input_desktop::{DesktopCalls, DesktopId};
use super::target_window::WindowCalls;
use crate::system_calls::{SystemCalls, last_error};

/// Without `DESKTOP_JOURNALPLAYBACK` the system refuses all keys with error 5. No documentation says so.
pub(super) const DESKTOP_ACCESS: u32 =
    DESKTOP_READOBJECTS | DESKTOP_JOURNALPLAYBACK | DESKTOP_WRITEOBJECTS | DESKTOP_SWITCHDESKTOP;

fn window_handle(window: WindowId) -> HWND {
    ptr::without_provenance_mut(window.0 as usize)
}

/// A window can disappear at any moment. Every function here copes with a handle that is no longer valid.
impl WindowCalls for SystemCalls {
    fn front(&self) -> Option<WindowId> {
        // SAFETY: the call has no preconditions.
        let window = unsafe { GetForegroundWindow() };
        (!window.is_null()).then(|| WindowId(window.addr() as isize))
    }

    fn exists(&self, window: WindowId) -> bool {
        // SAFETY: the system checks the handle.
        unsafe { IsWindow(window_handle(window)) != 0 }
    }

    fn is_visible(&self, window: WindowId) -> bool {
        // SAFETY: the system checks the handle.
        unsafe { IsWindowVisible(window_handle(window)) != 0 }
    }

    fn answers(&self, window: WindowId) -> bool {
        const LIMIT_IN_MILLISECONDS: u32 = 500;
        let window = window_handle(window);
        // SAFETY: the system checks the handle. The message has no content, and nobody asks for its result.
        let answer = unsafe {
            SendMessageTimeoutW(
                window,
                WM_NULL,
                0,
                0,
                SMTO_ABORTIFHUNG,
                LIMIT_IN_MILLISECONDS,
                ptr::null_mut(),
            )
        };
        answer != 0
    }

    fn is_minimized(&self, window: WindowId) -> bool {
        // SAFETY: the system checks the handle.
        unsafe { IsIconic(window_handle(window)) != 0 }
    }

    fn show_restored(&self, window: WindowId) {
        // SAFETY: the system checks the handle.
        unsafe { ShowWindow(window_handle(window), SW_RESTORE) };
    }

    fn own_thread(&self) -> u32 {
        // SAFETY: the call has no preconditions.
        unsafe { GetCurrentThreadId() }
    }

    fn thread_of(&self, window: WindowId) -> u32 {
        // SAFETY: the system checks the handle, and nobody asks for the process.
        unsafe { GetWindowThreadProcessId(window_handle(window), ptr::null_mut()) }
    }

    fn share_input(&self, own_thread: u32, other_thread: u32) -> bool {
        // SAFETY: the system checks the threads.
        unsafe { AttachThreadInput(own_thread, other_thread, TRUE) != 0 }
    }

    fn unshare_input(&self, own_thread: u32, other_thread: u32) {
        // SAFETY: the system checks the threads.
        unsafe { AttachThreadInput(own_thread, other_thread, FALSE) };
    }

    fn bring_to_top(&self, window: WindowId) {
        // SAFETY: the system checks the handle.
        unsafe { BringWindowToTop(window_handle(window)) };
    }

    fn set_foreground(&self, window: WindowId) {
        // SAFETY: the system checks the handle.
        unsafe { SetForegroundWindow(window_handle(window)) };
    }

    fn set_focus(&self, window: WindowId) {
        // SAFETY: the system checks the handle.
        unsafe { SetFocus(window_handle(window)) };
    }
}

fn desktop_handle(desktop: DesktopId) -> HDESK {
    ptr::without_provenance_mut(desktop.0 as usize)
}

fn desktop_id(handle: HDESK) -> Option<DesktopId> {
    (!handle.is_null()).then(|| DesktopId(handle.addr() as isize))
}

impl DesktopCalls for SystemCalls {
    fn current_desktop(&self) -> Option<DesktopId> {
        // SAFETY: the calls have no preconditions.
        desktop_id(unsafe { GetThreadDesktop(GetCurrentThreadId()) })
    }

    fn open_input_desktop(&self) -> Result<DesktopId, u32> {
        const NO_FLAGS: u32 = 0;
        // SAFETY: the call has no preconditions.
        desktop_id(unsafe { OpenInputDesktop(NO_FLAGS, FALSE, DESKTOP_ACCESS) }).ok_or_else(last_error)
    }

    fn move_thread_to(&self, desktop: DesktopId) -> Result<(), u32> {
        // SAFETY: the system checks the handle.
        let moved = unsafe { SetThreadDesktop(desktop_handle(desktop)) != 0 };
        if moved { Ok(()) } else { Err(last_error()) }
    }

    fn close_desktop(&self, desktop: DesktopId) {
        // SAFETY: the system checks the handle and refuses one that a thread still uses.
        unsafe { CloseDesktop(desktop_handle(desktop)) };
    }

    fn desktop_name(&self, desktop: DesktopId) -> Option<String> {
        let mut name = [0_u16; 256];
        // SAFETY: every bit pattern is a valid array of numbers.
        let is_known = unsafe { read_property(desktop, UOI_NAME, &mut name) };
        let name = text_until_zero(&name);
        (is_known && !name.is_empty()).then_some(name)
    }

    fn receives_input(&self, desktop: DesktopId) -> bool {
        let mut receives_input = FALSE;
        // SAFETY: every bit pattern is a valid number.
        let is_known = unsafe { read_property(desktop, UOI_IO, &mut receives_input) };
        is_known && receives_input != 0
    }
}

/// Returns whether the system knows the answer.
///
/// # Safety
///
/// The system writes any bit pattern to `property`, so all of them have to be valid.
unsafe fn read_property<T>(desktop: DesktopId, index: i32, property: &mut T) -> bool {
    let size = size_of::<T>() as u32;
    let property = ptr::from_mut(property).cast();
    // SAFETY: the pointer and the size describe `property`. The system checks the handle.
    unsafe { GetUserObjectInformationW(desktop_handle(desktop), index, property, size, ptr::null_mut()) != 0 }
}
