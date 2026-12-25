//! What the popup and the recording indicator have in common as windows.

use std::time::Duration;
use std::{io, ptr};

use tool_os::windows::{MemoryBitmap, Window, WindowHandler, WindowSpec, check};
use windows_sys::Win32::Foundation::{HWND, LRESULT};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY, UpdateWindow,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HWND_TOPMOST, MA_NOACTIVATE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WM_DPICHANGED, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_PAINT,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::layout::Size;
use crate::timer;

/// The place where windows appear. Tests replace it, so that nobody sees their windows.
pub(crate) trait Screen {
    /// The main monitor in pixels, taskbar included.
    fn size(&self) -> Size;

    /// Resolution that the texts are made for.
    fn dots_per_inch(&self) -> i32;

    /// Shows a finished window above all others and has it painted at once.
    fn reveal(&self, window: HWND) -> io::Result<()>;
}

pub(crate) struct MainMonitor;

impl Screen for MainMonitor {
    fn size(&self) -> Size {
        // SAFETY: the function only reads a setting.
        let metric = |index| unsafe { GetSystemMetrics(index) };
        Size { width: metric(SM_CXSCREEN), height: metric(SM_CYSCREEN) }
    }

    fn dots_per_inch(&self) -> i32 {
        // SAFETY: the function only reads a setting.
        unsafe { GetDpiForSystem() as i32 }
    }

    /// `SWP_NOACTIVATE` leaves the keyboard with the window in use. Otherwise dictated text would be lost.
    fn reveal(&self, window: HWND) -> io::Result<()> {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // SAFETY: both functions refuse handles of windows that do not exist.
        unsafe {
            check(SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, flags))?;
            // Otherwise the window stays empty until everything else has been done that waits in the queue.
            check(UpdateWindow(window))
        }
    }
}

pub(super) struct OverlaySpec {
    pub(super) class_name: &'static str,
    pub(super) position: (i32, i32),
    pub(super) size: Size,
    /// The window receives `WM_TIMER` whenever this time has passed.
    pub(super) timer: Duration,
}

/// Creates a window and shows it as soon as it is complete.
pub(super) fn open(
    screen: &dyn Screen,
    spec: &OverlaySpec,
    handler: impl WindowHandler + 'static,
) -> io::Result<Window> {
    let window = Window::create(
        &WindowSpec {
            class_name: spec.class_name,
            style: WS_POPUP,
            extended_style: WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            x: spec.position.0,
            y: spec.position.1,
            width: spec.size.width,
            height: spec.size.height,
            ..WindowSpec::default()
        },
        handler,
    )?;
    screen.reveal(window.handle())?;
    timer::start(window.handle(), spec.timer)?;
    Ok(window)
}

/// Answers the messages that both windows treat alike.
pub(super) fn answer(window: HWND, message: u32, picture: &MemoryBitmap) -> Option<LRESULT> {
    match message {
        WM_PAINT => {
            paint(window, picture);
            Some(0)
        }
        // The picture covers the whole window. Erasing it first would make the wave flicker.
        WM_ERASEBKGND => Some(1),
        WM_MOUSEACTIVATE => Some(MA_NOACTIVATE as LRESULT),
        // The size stays as it was measured, whatever the monitor.
        WM_DPICHANGED => Some(0),
        _ => None,
    }
}

/// Has the window painted again.
pub(super) fn redraw(window: HWND) {
    // SAFETY: the handle comes from a message to this window, so it is not null, which would mean all
    // windows of the desktop.
    unsafe { InvalidateRect(window, ptr::null(), 0) };
}

/// Errors are left alone. The wave is painted so often that they would fill the log.
fn paint(window: HWND, picture: &MemoryBitmap) {
    let mut painting = PAINTSTRUCT::default();
    // SAFETY: the window is handling `WM_PAINT`, and the picture outlives the call.
    unsafe {
        let context = BeginPaint(window, &mut painting);
        let (width, height) = (picture.width() as i32, picture.height() as i32);
        BitBlt(context, 0, 0, width, height, picture.context(), 0, 0, SRCCOPY);
        EndPaint(window, &painting);
    }
}
