//! Size and content of the virtual desktop.

use std::{io, ptr};

use tool_core::screen::{Rect, ScreenError};
use tool_os::screen_error;
use tool_os::windows::{MemoryBitmap, check};
use windows_sys::Win32::Graphics::Gdi::{BitBlt, CAPTUREBLT, GetWindowDC, HDC, ReleaseDC, SRCCOPY};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SYSTEM_METRICS_INDEX,
};

/// The rectangle around all monitors that are connected at this moment.
pub(crate) fn desktop_area() -> Result<Rect, ScreenError> {
    // SAFETY: the call has no conditions.
    area(|index| unsafe { GetSystemMetrics(index) })
}

fn area(metric: impl Fn(SYSTEM_METRICS_INDEX) -> i32) -> Result<Rect, ScreenError> {
    let side = |index| u32::try_from(metric(index)).ok().filter(|length| *length > 0);
    let (Some(width), Some(height)) = (side(SM_CXVIRTUALSCREEN), side(SM_CYVIRTUALSCREEN)) else {
        return Err(ScreenError::new("Windows reports no monitor"));
    };
    Ok(Rect { x: metric(SM_XVIRTUALSCREEN), y: metric(SM_YVIRTUALSCREEN), width, height })
}

/// What is visible in `area` now, without the mouse pointer.
pub(crate) fn picture_of_screen(area: Rect) -> Result<MemoryBitmap, ScreenError> {
    let picture = MemoryBitmap::new(area.width, area.height).map_err(|error| screen_error(&error))?;
    copy_screen(area.x, area.y, &picture).map_err(|error| screen_error(&error))?;
    Ok(picture)
}

/// Fills a picture with what is visible at this position of the desktop.
pub(crate) fn copy_screen(left: i32, top: i32, picture: &MemoryBitmap) -> io::Result<()> {
    let screen = ScreenContext::open()?;
    let (width, height) = (picture.width() as i32, picture.height() as i32);
    // `CAPTUREBLT` includes translucent windows.
    let operation = SRCCOPY | CAPTUREBLT;
    // SAFETY: both contexts are open during the call, and the size is that of the picture.
    check(unsafe { BitBlt(picture.context(), 0, 0, width, height, screen.0, left, top, operation) })
}

/// The device context of all monitors together.
struct ScreenContext(HDC);

impl ScreenContext {
    fn open() -> io::Result<Self> {
        // SAFETY: null asks for the screen instead of a window.
        let context = unsafe { GetWindowDC(ptr::null_mut()) };
        // Windows promises no error code for this call.
        let refused = || io::Error::other("Windows refuses access to the screen (GetWindowDC)");
        if context.is_null() { Err(refused()) } else { Ok(Self(context)) }
    }
}

impl Drop for ScreenContext {
    fn drop(&mut self) {
        // SAFETY: the context was opened for the screen, on this thread: a raw handle cannot be sent.
        unsafe { ReleaseDC(ptr::null_mut(), self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_area_covers_the_monitors_to_the_left_and_above() {
        let metric = |index| match index {
            SM_XVIRTUALSCREEN => -1920,
            SM_YVIRTUALSCREEN => -300,
            SM_CXVIRTUALSCREEN => 5760,
            SM_CYVIRTUALSCREEN => 1740,
            other => panic!("metric {other}"),
        };
        assert_eq!(area(metric).unwrap(), Rect { x: -1920, y: -300, width: 5760, height: 1740 });
    }

    #[test]
    fn a_desktop_without_a_monitor_is_an_error() {
        assert!(area(|_| 0).is_err());
    }
}
