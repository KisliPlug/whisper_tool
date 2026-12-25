//! The window in which the user marks a region.

use std::cell::Cell;
use std::rc::Rc;
use std::{io, ptr};

use tool_core::screen::{Rect, ScreenError};
use tool_os::error_text;
use tool_os::windows::{Window, WindowHandler, WindowSpec, check, run_message_loop};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, UpdateWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDC_CROSS, LWA_ALPHA, PostQuitMessage, SW_SHOW, SetForegroundWindow, SetLayeredWindowAttributes,
    ShowWindow, WM_CAPTURECHANGED, WM_CLOSE, WM_DPICHANGED, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::cancellation::RunningSelection;
use crate::canvas::{Background, Canvas};
use crate::geometry::{PicturePart, Point};
use crate::selection::{Reaction, Selection};

/// Opacity of the window over the live screen, 55 percent.
const LIVE_OPACITY: u8 = 140;

/// Covers `area` with a window until the user has marked a region. `None` means cancelled.
///
/// The window is off the screen when the function returns, so that the next picture does not show it.
pub(crate) fn pick_region(
    area: Rect,
    background: Background,
    selection: &RunningSelection<'_>,
) -> Result<Option<Rect>, ScreenError> {
    let spec = window_spec(area, &background);
    let failed = |error: io::Error| {
        ScreenError::new(format!("the selection window has failed: {}", error_text(&error)))
    };
    let (picker, region) = Picker::new(area, background).map_err(failed)?;
    let window = Window::create(&spec, picker).map_err(failed)?;
    if spec.extended_style & WS_EX_LAYERED != 0 {
        set_opacity(&window, LIVE_OPACITY).map_err(failed)?;
    }
    if let Some(_connected) = selection.connect(&window) {
        show_in_front(&window);
        let _escape = EscapeKey::reserve(&window);
        run_message_loop().map_err(failed)?;
    }
    drop(window);
    // SAFETY: the call has no conditions. It fails when no picture is being composed for a monitor, and
    // then there is nothing to wait for.
    unsafe { DwmFlush() };
    Ok(region.get())
}

fn window_spec(area: Rect, background: &Background) -> WindowSpec<'static> {
    let translucent = match background {
        Background::Frozen(_) => 0,
        Background::Plain => WS_EX_LAYERED,
    };
    WindowSpec {
        class_name: "WhisperRegionPicker",
        title: "Region",
        style: WS_POPUP,
        extended_style: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | translucent,
        x: area.x,
        y: area.y,
        width: area.width as i32,
        height: area.height as i32,
        owner: ptr::null_mut(),
        cursor: IDC_CROSS,
    }
}

fn set_opacity(window: &Window, opacity: u8) -> io::Result<()> {
    // SAFETY: the window exists.
    check(unsafe { SetLayeredWindowAttributes(window.handle(), 0, opacity, LWA_ALPHA) })
}

fn show_in_front(window: &Window) {
    // SAFETY: the window exists and belongs to this thread.
    unsafe {
        ShowWindow(window.handle(), SW_SHOW);
        // Paints now instead of after the first messages.
        UpdateWindow(window.handle());
        // Windows can refuse to take the keyboard from another program. The mouse works anyway, and Esc
        // is reserved separately.
        SetForegroundWindow(window.handle());
    }
}

/// Esc cancels even when another program has the keyboard. That program does not notice the key.
struct EscapeKey<'a> {
    window: &'a Window,
}

impl<'a> EscapeKey<'a> {
    const ID: i32 = 1;

    fn reserve(window: &'a Window) -> Self {
        // SAFETY: the window exists and belongs to this thread. The call fails when another program has
        // reserved the key. Then Esc works as long as the window has the keyboard.
        unsafe { RegisterHotKey(window.handle(), Self::ID, MOD_NOREPEAT, u32::from(VK_ESCAPE)) };
        Self { window }
    }
}

impl Drop for EscapeKey<'_> {
    fn drop(&mut self) {
        // SAFETY: the window exists. Without a reservation the call does nothing.
        unsafe { UnregisterHotKey(self.window.handle(), Self::ID) };
    }
}

/// Receives the messages of the window.
struct Picker {
    area: Rect,
    canvas: Canvas,
    selection: Selection,
    region: Rc<Cell<Option<Rect>>>,
}

impl Picker {
    /// The second value holds the marked region after the message loop has ended.
    fn new(area: Rect, background: Background) -> io::Result<(Self, Rc<Cell<Option<Rect>>>)> {
        let canvas = Canvas::new(area, background)?;
        let region = Rc::new(Cell::new(None));
        Ok((Self { area, canvas, selection: Selection::default(), region: region.clone() }, region))
    }

    /// Mouse messages carry the position inside the window, as two signed numbers of 16 bits.
    fn position(&self, lparam: LPARAM) -> Point {
        let (x, y) = (lparam as i16, (lparam >> 16) as i16);
        Point { x: self.area.x + i32::from(x), y: self.area.y + i32::from(y) }
    }

    fn react(&mut self, window: HWND, reaction: Reaction) {
        match reaction {
            Reaction::Nothing => {}
            Reaction::Outline(first, second) => {
                for part in self.canvas.draw_outline(first, second) {
                    request_painting(window, part);
                }
            }
            Reaction::Finish(region) => {
                self.region.set(region);
                // SAFETY: the call has no conditions.
                unsafe { PostQuitMessage(0) };
            }
        }
    }

    fn paint(&self, window: HWND) {
        let mut request = PAINTSTRUCT::default();
        // SAFETY: the window exists while it receives messages. The context is used only until `EndPaint`.
        unsafe {
            let context = BeginPaint(window, &mut request);
            self.canvas.show(context, request.rcPaint);
            EndPaint(window, &request);
        }
    }
}

impl WindowHandler for Picker {
    fn handle(&mut self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let reaction = match message {
            WM_LBUTTONDOWN => {
                // The release has to arrive here, wherever the mouse is by then.
                // SAFETY: the window exists and belongs to this thread.
                unsafe { SetCapture(window) };
                self.selection.press(self.position(lparam))
            }
            WM_MOUSEMOVE => self.selection.move_to(self.position(lparam)),
            WM_LBUTTONUP => {
                // SAFETY: the call has no conditions.
                unsafe { ReleaseCapture() };
                self.selection.release()
            }
            // Another window has taken the mouse and will receive the release.
            WM_CAPTURECHANGED => self.selection.release(),
            WM_KEYDOWN if wparam == usize::from(VK_ESCAPE) => self.selection.cancel(),
            WM_HOTKEY | WM_CLOSE => self.selection.cancel(),
            WM_PAINT => {
                self.paint(window);
                Reaction::Nothing
            }
            // Windows proposes another size for the scaling of a monitor. The window keeps the size of
            // the desktop, because it shows the pixels of all monitors unscaled.
            WM_DPICHANGED => Reaction::Nothing,
            _ => return None,
        };
        self.react(window, reaction);
        Some(0)
    }
}

fn request_painting(window: HWND, part: PicturePart) {
    let (left, top) = (part.left as i32, part.top as i32);
    let part = RECT { left, top, right: left + part.width as i32, bottom: top + part.height as i32 };
    // SAFETY: the window exists while it receives messages.
    unsafe { InvalidateRect(window, &part, 0) };
}

#[cfg(test)]
mod tests {
    use tool_os::windows::MemoryBitmap;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_MESSAGE, PostMessageW, WM_RBUTTONDOWN};

    use super::*;

    const AREA: Rect = Rect { x: -300, y: -200, width: 640, height: 480 };

    /// Message-only windows are never visible.
    fn invisible_picker() -> (Window, Rc<Cell<Option<Rect>>>) {
        let (picker, region) = Picker::new(AREA, Background::Plain).unwrap();
        let spec =
            WindowSpec { class_name: "PickerWindowTest", owner: HWND_MESSAGE, ..WindowSpec::default() };
        (Window::create(&spec, picker).unwrap(), region)
    }

    fn post(window: &Window, message: u32, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: the messages of these tests carry no pointers.
        assert_ne!(unsafe { PostMessageW(window.handle(), message, wparam, lparam) }, 0);
    }

    fn at(x: i16, y: i16) -> LPARAM {
        (x as u16 as isize) | (isize::from(y) << 16)
    }

    fn click(window: &Window, position: LPARAM) {
        post(window, WM_LBUTTONDOWN, 0, position);
        post(window, WM_LBUTTONUP, 0, position);
    }

    /// The request to close at the end would cancel a selection that has not finished before.
    fn close(window: &Window) {
        post(window, WM_CLOSE, 0, 0);
        run_message_loop().unwrap();
    }

    #[test]
    fn two_clicks_mark_a_region_of_the_desktop() {
        let (window, region) = invisible_picker();
        click(&window, at(110, 20));
        post(&window, WM_MOUSEMOVE, 0, at(50, 60));
        click(&window, at(10, 70));
        close(&window);
        assert_eq!(region.get(), Some(Rect { x: -290, y: -180, width: 100, height: 50 }));
    }

    #[test]
    fn mouse_outside_of_the_window_has_a_negative_position() {
        let (window, region) = invisible_picker();
        click(&window, at(-10, -20));
        click(&window, at(30, 40));
        close(&window);
        assert_eq!(region.get(), Some(Rect { x: -310, y: -220, width: 40, height: 60 }));
    }

    #[test]
    fn region_is_kept_when_the_release_goes_elsewhere() {
        let (window, region) = invisible_picker();
        click(&window, at(0, 0));
        post(&window, WM_LBUTTONDOWN, 0, at(10, 10));
        post(&window, WM_CAPTURECHANGED, 0, 0);
        close(&window);
        assert_eq!(region.get(), Some(Rect { x: -300, y: -200, width: 10, height: 10 }));
    }

    #[test]
    fn escape_and_a_request_to_close_cancel() {
        for (message, wparam) in [(WM_KEYDOWN, usize::from(VK_ESCAPE)), (WM_HOTKEY, 1), (WM_CLOSE, 0)] {
            let (window, region) = invisible_picker();
            click(&window, at(0, 0));
            post(&window, WM_LBUTTONDOWN, 0, at(90, 90));
            post(&window, message, wparam, 0);
            post(&window, WM_LBUTTONUP, 0, at(90, 90));
            close(&window);
            assert_eq!(region.get(), None, "message {message}");
        }
    }

    #[test]
    fn other_keys_and_buttons_do_nothing() {
        let (window, region) = invisible_picker();
        click(&window, at(0, 0));
        post(&window, WM_KEYDOWN, usize::from(VK_RETURN), 0);
        post(&window, WM_RBUTTONDOWN, 0, at(5, 5));
        click(&window, at(20, 30));
        close(&window);
        assert_eq!(region.get(), Some(Rect { x: -300, y: -200, width: 20, height: 30 }));
    }

    #[test]
    fn window_covers_exactly_the_desktop() {
        let screen = Rc::new(MemoryBitmap::new(1, 1).unwrap());
        let frozen = window_spec(AREA, &Background::Frozen(screen));
        assert_eq!((frozen.x, frozen.y, frozen.width, frozen.height), (-300, -200, 640, 480));
        assert_eq!(frozen.style, WS_POPUP);
        assert_eq!(frozen.extended_style, WS_EX_TOOLWINDOW | WS_EX_TOPMOST);
        let live = window_spec(AREA, &Background::Plain);
        assert_eq!((live.x, live.y, live.width, live.height), (-300, -200, 640, 480));
        assert_eq!(live.extended_style, WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED);
    }
}
