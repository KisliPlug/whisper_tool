//! The last resort for a program that has neither a console nor a tray icon yet.

use std::ptr;

use tool_os::windows::wide;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW};

use crate::print::print_error;

/// Waits until the user has closed the message.
pub(crate) fn report_failure(reason: &str) {
    print_error(reason);
    let (text, title) = (wide(reason), wide("Whisper: startup failed"));
    // SAFETY: both texts end with a zero and outlive the call.
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_SETFOREGROUND);
    }
}
