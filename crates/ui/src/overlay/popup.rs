//! The popup that reports the outcome of an action.

use std::io;
use std::time::Duration;

use tool_core::notification::{Notification, USUAL_LIFETIME};
use tool_os::windows::{MemoryBitmap, Window, WindowHandler};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, WM_LBUTTONDOWN, WM_TIMER};

use super::Stage;
use super::appearance::{DONE, FAILED, FontRole, MUTED_TEXT, TEXT};
use super::layout::{self, Alignment, Column, Row, Size, TextMeasure, WindowLayout};
use super::painting::draw_window;
use super::surface::{self, OverlaySpec};

pub fn layout(measure: &dyn TextMeasure, popup: &Notification) -> WindowLayout {
    const FRAME: i32 = 3;
    const PADDING: i32 = 14;
    const WIDEST_LINE: i32 = 560;
    let palette = if popup.succeeded { DONE } else { FAILED };
    let subject = popup.subject_line();
    let detail = popup.detail.as_deref().filter(|detail| !detail.is_empty());
    let row = |role, color, text| Row {
        role,
        color,
        text,
        widest_line: Some(WIDEST_LINE),
        gap_above: 0,
        gap_below: 0,
    };
    let title = row(FontRole::PopupTitle, palette.title, popup.title.as_str());
    let title = Row { widest_line: None, gap_above: 12, gap_below: 4, ..title };
    let subject = subject.as_deref().map(|subject| row(FontRole::PopupSubject, TEXT, subject));
    let detail = detail.map(|detail| Row { gap_above: 6, ..row(FontRole::PopupText, MUTED_TEXT, detail) });
    let message = row(FontRole::PopupText, TEXT, popup.message.as_str());
    let message = Row { gap_above: 8, gap_below: 14, ..message };

    let rows = [Some(title), subject, detail, Some(message)].into_iter().flatten().collect();
    let column =
        Column { alignment: Alignment::Left, margin: FRAME + PADDING, smallest_width: 0, top: FRAME };
    let texts = layout::stack(measure, rows, &column);
    let size = Size { width: texts.window_width, height: texts.bottom + FRAME };
    WindowLayout { size, frame_width: FRAME, palette, labels: texts.labels, meter: None }
}

/// Lower right corner of the main monitor.
pub fn position(screen: Size, window: Size) -> (i32, i32) {
    const DISTANCE_RIGHT: i32 = 28;
    const DISTANCE_BELOW: i32 = 56;
    layout::on_screen(
        screen.width - window.width - DISTANCE_RIGHT,
        screen.height - window.height - DISTANCE_BELOW,
    )
}

/// How long the popup stays when nobody clicks on it.
pub fn lifetime(requested: Option<Duration>) -> Duration {
    const SHORTEST: Duration = Duration::from_secs(1);
    requested.map_or(USUAL_LIFETIME, |lifetime| lifetime.max(SHORTEST))
}

pub(super) fn open(stage: &Stage, popup: &Notification) -> io::Result<Window> {
    let layout = layout(&stage.fonts, popup);
    let picture = draw_window(&layout, &stage.fonts)?;
    let spec = OverlaySpec {
        class_name: "WhisperToolPopup",
        position: position(stage.screen.size(), layout.size),
        size: layout.size,
        timer: lifetime(popup.lifetime),
    };
    surface::open(&*stage.screen, &spec, PopupWindow { picture })
}

struct PopupWindow {
    picture: MemoryBitmap,
}

impl WindowHandler for PopupWindow {
    fn handle(&mut self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            // Its time is over, or somebody has clicked on it.
            WM_TIMER | WM_LBUTTONDOWN => {
                // SAFETY: a window receives messages only on the thread that owns it.
                unsafe { DestroyWindow(window) };
                Some(0)
            }
            _ => surface::answer(window, message, &self.picture),
        }
    }
}
