//! The timer of a window.

use std::io;
use std::time::Duration;

use tool_os::windows::check;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, USER_TIMER_MAXIMUM};

/// No window needs more than one.
const NUMBER: usize = 1;

/// The window receives `WM_TIMER` whenever this time has passed. A timer that is running begins anew.
///
/// It ends together with its window, so it can never reach the next one.
pub(crate) fn start(window: HWND, interval: Duration) -> io::Result<()> {
    let interval = u32::try_from(interval.as_millis()).unwrap_or(USER_TIMER_MAXIMUM);
    // SAFETY: no callback is given, and the function refuses windows that do not belong to this thread.
    if unsafe { SetTimer(window, NUMBER, interval, None) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Fails when no timer is running.
pub(crate) fn stop(window: HWND) -> io::Result<()> {
    // SAFETY: the function refuses windows without this timer.
    check(unsafe { KillTimer(window, NUMBER) })
}
