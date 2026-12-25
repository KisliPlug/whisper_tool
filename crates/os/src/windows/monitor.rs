//! What Windows knows about the monitors.

use std::io;

use tool_core::screen::Rect;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};

use super::check;

/// The part of the monitor at this place that the taskbar leaves free. When no monitor is there, the nearest one
/// counts.
pub fn free_part_of_monitor(x: i32, y: i32) -> io::Result<Rect> {
    let mut found = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..MONITORINFO::default() };
    // SAFETY: the structure is writable and says how large it is. With this flag there is always a monitor.
    check(unsafe {
        GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut found)
    })?;
    let free = found.rcWork;
    Ok(Rect {
        x: free.left,
        y: free.top,
        width: free.left.abs_diff(free.right),
        height: free.top.abs_diff(free.bottom),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_monitor_has_room_for_windows() {
        let free = free_part_of_monitor(0, 0).unwrap();
        assert!(free.x >= 0 && free.y >= 0, "{free:?}");
        assert!(free.width > 0 && free.height > 0, "{free:?}");
    }
}
