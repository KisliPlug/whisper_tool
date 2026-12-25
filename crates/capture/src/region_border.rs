//! The red border around the region that is being recorded.

use std::ptr;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use tool_core::screen::{Rect, RegionBorder, ScreenError, VisibleBorder};
use tool_os::screen_error;
use tool_os::windows::{Window, WindowHandler, WindowSpec, run_message_loop};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DC_BRUSH, FillRect, GetStockObject, HDC, SetDCBrushColor, UpdateWindow,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDC_ARROW, PostThreadMessageW, SW_SHOWNOACTIVATE, ShowWindow, WM_DPICHANGED, WM_ERASEBKGND, WM_QUIT,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::geometry::strips_around;

const THICKNESS: u32 = 4;
/// `#ff2020`. GDI expects blue, green and red, from the highest byte to the lowest.
const RED: COLORREF = 0x0020_20ff;

pub(crate) struct RedBorder;

impl RegionBorder for RedBorder {
    fn show(&self, region: Rect) -> Result<Box<dyn VisibleBorder>, ScreenError> {
        let border = BorderThread::start(move || show_strips(region))?;
        Ok(Box::new(border))
    }
}

/// Windows need a thread that handles their messages, and the caller has other work to do.
struct BorderThread {
    id: u32,
    thread: Option<JoinHandle<()>>,
}

impl VisibleBorder for BorderThread {}

impl BorderThread {
    /// Returns when `open` has opened its windows on the new thread.
    fn start<F>(open: F) -> Result<Self, ScreenError>
    where
        F: FnOnce() -> Result<Vec<Window>, ScreenError> + Send + 'static,
    {
        let (report, reported) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("recording-border".into())
            .spawn(move || keep_open(open, &report))
            .map_err(|error| screen_error(&error))?;
        // Without a report the thread has panicked.
        let id = reported.recv().unwrap_or_else(|_| Err(ScreenError::new("the border has failed")))?;
        Ok(Self { id, thread: Some(thread) })
    }
}

impl Drop for BorderThread {
    fn drop(&mut self) {
        // SAFETY: the message carries no pointers. The number still belongs to our thread, because the
        // system does not give it away before `thread` is dropped.
        let is_running = unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) } != 0;
        if let Some(thread) = self.thread.take().filter(|_| is_running) {
            // The panic hook has reported a panic already.
            let _ = thread.join();
        }
    }
}

/// Reports the number of this thread, or why there are no windows, and handles messages until `WM_QUIT`.
fn keep_open<F>(open: F, report: &Sender<Result<u32, ScreenError>>)
where
    F: FnOnce() -> Result<Vec<Window>, ScreenError>,
{
    let windows = open();
    // SAFETY: the call has no conditions.
    let id = unsafe { GetCurrentThreadId() };
    // `BorderThread::start` waits for this message, so that it cannot get lost.
    let _ = report.send(windows.as_ref().map(|_| id).map_err(ScreenError::clone));
    if windows.is_ok() {
        // An error ends the loop as well. The border then disappears before the recording ends.
        let _ = run_message_loop();
    }
}

fn show_strips(region: Rect) -> Result<Vec<Window>, ScreenError> {
    let windows: Vec<Window> = strips_around(region, THICKNESS)
        .into_iter()
        .map(|strip| Window::create(&window_spec(strip), Strip::new(strip)))
        .collect::<Result<_, _>>()
        .map_err(|error| screen_error(&error))?;
    for window in &windows {
        // SAFETY: the window exists and belongs to this thread.
        unsafe {
            ShowWindow(window.handle(), SW_SHOWNOACTIVATE);
            UpdateWindow(window.handle());
        }
    }
    Ok(windows)
}

/// The recorded program keeps the keyboard: these windows never take it.
fn window_spec(strip: Rect) -> WindowSpec<'static> {
    WindowSpec {
        class_name: "WhisperRecordingBorder",
        title: "Recording",
        style: WS_POPUP,
        extended_style: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        x: strip.x,
        y: strip.y,
        width: strip.width as i32,
        height: strip.height as i32,
        owner: ptr::null_mut(),
        cursor: IDC_ARROW,
    }
}

/// One side of the border.
struct Strip {
    /// From its own top left corner.
    area: RECT,
}

impl Strip {
    fn new(strip: Rect) -> Self {
        Self { area: RECT { left: 0, top: 0, right: strip.width as i32, bottom: strip.height as i32 } }
    }
}

impl WindowHandler for Strip {
    fn handle(&mut self, _: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            // The background is all there is. Windows asks for it whenever a part has to be painted.
            WM_ERASEBKGND => {
                let context = wparam as HDC;
                // SAFETY: the message carries a context that is valid until it has been answered.
                unsafe {
                    SetDCBrushColor(context, RED);
                    FillRect(context, &self.area, GetStockObject(DC_BRUSH));
                }
                Some(1)
            }
            // Windows proposes another size for the scaling of a monitor, but regions are not scaled.
            WM_DPICHANGED => Some(0),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use tool_os::windows::MemoryBitmap;
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_MESSAGE, SendMessageW, WM_NCDESTROY};

    use super::*;

    struct ReportsItsEnd(Sender<()>);

    impl WindowHandler for ReportsItsEnd {
        fn handle(&mut self, _: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
            if message == WM_NCDESTROY {
                self.0.send(()).unwrap();
            }
            None
        }
    }

    /// Message-only windows are never visible.
    fn invisible(class_name: &'static str) -> WindowSpec<'static> {
        WindowSpec { class_name, owner: HWND_MESSAGE, ..WindowSpec::default() }
    }

    #[test]
    fn border_exists_until_it_is_dropped() {
        let (end, ended) = mpsc::channel();
        let border = BorderThread::start(move || {
            let window = Window::create(&invisible("BorderThreadTest"), ReportsItsEnd(end)).unwrap();
            Ok(vec![window])
        });
        let border = border.unwrap();
        assert!(ended.try_recv().is_err());
        drop(border);
        assert!(ended.try_recv().is_ok());
    }

    #[test]
    fn failures_reach_the_caller() {
        let error = BorderThread::start(|| Err(ScreenError::new("no window"))).err().unwrap();
        assert_eq!(error.to_string(), "no window");
        assert!(BorderThread::start(|| panic!("expected by the test")).is_err());
    }

    #[test]
    fn strip_is_filled_with_red() {
        let strip = Rect { x: -4, y: 7, width: 3, height: 2 };
        let window = Window::create(&invisible("BorderStripTest"), Strip::new(strip)).unwrap();
        let screen = MemoryBitmap::new(4, 2).unwrap();
        // SAFETY: the window belongs to this thread, and the context is valid during the call.
        let answer = unsafe { SendMessageW(window.handle(), WM_ERASEBKGND, screen.context() as WPARAM, 0) };
        assert_eq!(answer, 1);
        let red: [u8; 4] = [0x20, 0x20, 0xff, 0];
        let row = [red, red, red, [0; 4]];
        assert_eq!(screen.pixels().as_chunks::<4>().0, [row, row].concat());
    }

    #[test]
    fn strips_do_not_take_the_keyboard() {
        let spec = window_spec(Rect { x: -4, y: 7, width: 300, height: 4 });
        assert_eq!((spec.x, spec.y, spec.width, spec.height), (-4, 7, 300, 4));
        assert_eq!(spec.extended_style, WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE);
    }
}
