//! What the user has set for the mouse.

use std::io;

use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWHEELSCROLLLINES, SystemParametersInfoW};

use super::check;

/// How many lines one notch of the wheel scrolls. A very large number stands for a whole page.
pub fn lines_per_notch() -> io::Result<u32> {
    let mut lines = 0_u32;
    // SAFETY: Windows writes one number of this size.
    check(unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0) })?;
    Ok(lines)
}
