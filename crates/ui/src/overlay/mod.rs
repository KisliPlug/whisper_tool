//! Windows that lie above all others: the popup and the recording indicator.

pub mod appearance;
pub mod fonts;
pub mod indicator;
pub mod layout;
pub mod level_meter;
pub mod line_breaking;
pub mod painting;
pub mod popup;
mod surface;

use std::io;
use std::sync::Arc;

use tool_core::input_level::InputLevel;
use tool_core::notification::Notification;
use tool_core::recording_mode::RecordingMode;
use tool_os::windows::Window;

use fonts::Fonts;
pub(crate) use surface::{MainMonitor, Screen};

/// What a window needs to appear.
struct Stage {
    screen: Box<dyn Screen>,
    fonts: Fonts,
}

/// Shows at most one popup and one recording indicator, which do not affect each other.
pub(crate) struct Overlays {
    stage: Stage,
    level: Arc<InputLevel>,
    popup: Option<Window>,
    indicator: Option<Window>,
}

impl Overlays {
    pub(crate) fn new(screen: Box<dyn Screen>, level: Arc<InputLevel>) -> io::Result<Self> {
        // A later change of the resolution has no effect.
        let fonts = Fonts::new(screen.dots_per_inch())?;
        Ok(Self { stage: Stage { screen, fonts }, level, popup: None, indicator: None })
    }

    /// Replaces the popup that is still visible.
    pub(crate) fn show_popup(&mut self, notification: &Notification) -> io::Result<()> {
        drop(self.popup.take());
        self.popup = Some(popup::open(&self.stage, notification)?);
        Ok(())
    }

    /// Replaces the indicator that is still visible. The meter begins with silence.
    pub(crate) fn show_indicator(
        &mut self,
        mode: RecordingMode,
        device_label: Option<&str>,
    ) -> io::Result<()> {
        self.hide_indicator();
        self.indicator = Some(indicator::open(&self.stage, mode, device_label, Arc::clone(&self.level))?);
        Ok(())
    }

    pub(crate) fn hide_indicator(&mut self) {
        drop(self.indicator.take());
    }
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use windows_sys::Win32::Foundation::{HWND, LRESULT, RECT};
    use windows_sys::Win32::Graphics::Gdi::GetUpdateRect;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, MA_NOACTIVATE, SendMessageW,
        WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_TIMER,
    };

    use super::*;
    use crate::fakes::FakeScreen;
    use crate::inspection::exists;

    fn overlays(screen: &FakeScreen) -> Overlays {
        Overlays::new(Box::new(screen.clone()), Arc::new(InputLevel::default())).unwrap()
    }

    fn popup(overlays: &mut Overlays, screen: &FakeScreen) -> HWND {
        overlays.show_popup(&Notification::success("Voice Input Ready", "Text sent.")).unwrap();
        screen.revealed_window()
    }

    fn indicator(overlays: &mut Overlays, screen: &FakeScreen) -> HWND {
        overlays.show_indicator(RecordingMode::Voice, Some("HP 320")).unwrap();
        screen.revealed_window()
    }

    fn send(window: HWND, message: u32) -> LRESULT {
        // SAFETY: the window belongs to this thread, and the messages carry no pointers.
        unsafe { SendMessageW(window, message, 0, 0) }
    }

    #[test]
    fn a_new_popup_replaces_the_old_one() {
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        let first = popup(&mut overlays, &screen);
        let second = popup(&mut overlays, &screen);
        assert!(!exists(first) && exists(second));
    }

    #[test]
    fn a_popup_closes_after_a_click_or_when_its_time_is_over() {
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        for message in [WM_LBUTTONDOWN, WM_TIMER] {
            let popup = popup(&mut overlays, &screen);
            send(popup, message);
            assert!(!exists(popup), "{message:#x}");
        }
    }

    #[test]
    fn the_indicator_stays_until_the_recording_ends() {
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        let first = indicator(&mut overlays, &screen);
        let popup = popup(&mut overlays, &screen);
        send(first, WM_LBUTTONDOWN);
        send(first, WM_TIMER);
        assert!(exists(first));

        let second = indicator(&mut overlays, &screen);
        assert!(!exists(first) && exists(second));
        overlays.hide_indicator();
        assert!(!exists(second) && exists(popup));
    }

    /// Otherwise dictated text would not reach the window in use.
    #[test]
    fn windows_never_take_the_keyboard() {
        const NOT_ACTIVATED_NOT_IN_THE_TASKBAR_TOPMOST: u32 = 0x0800_0088;
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        for window in [popup(&mut overlays, &screen), indicator(&mut overlays, &screen)] {
            // SAFETY: the window exists.
            let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 };
            assert_eq!(style, NOT_ACTIVATED_NOT_IN_THE_TASKBAR_TOPMOST);
            assert_eq!(send(window, WM_MOUSEACTIVATE), MA_NOACTIVATE as LRESULT);
        }
    }

    #[test]
    fn windows_are_complete_before_they_become_visible() {
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        let windows = [popup(&mut overlays, &screen), indicator(&mut overlays, &screen)];
        let [popup, indicator] = windows.map(|window| {
            let mut area = RECT::default();
            // SAFETY: the window exists, and `area` is ours.
            unsafe {
                assert_eq!(IsWindowVisible(window), 0);
                assert_ne!(GetWindowRect(window, &mut area), 0);
            }
            area
        });
        // The screen has 1920 x 1080 pixels.
        assert_eq!((popup.right, popup.bottom), (1892, 1024));
        assert_eq!((indicator.left + indicator.right, indicator.bottom), (1920, 940));
    }

    /// A popup is visible for a moment.
    #[test]
    #[ignore = "needs a desktop"]
    fn visible_windows_are_painted_already() {
        let mut overlays = Overlays::new(Box::new(MainMonitor), Arc::default()).unwrap();
        overlays.show_popup(&Notification::success("Voice Input Ready", "Text sent.")).unwrap();
        let popup = overlays.popup.as_ref().unwrap().handle();
        // SAFETY: the window exists, and the function does not need a place for the rectangle.
        let is_incomplete = unsafe { GetUpdateRect(popup, ptr::null_mut(), 0) };
        assert_eq!(is_incomplete, 0);
    }

    #[test]
    fn the_caller_learns_about_errors() {
        let screen = FakeScreen::default();
        let mut overlays = overlays(&screen);
        let popup = popup(&mut overlays, &screen);
        screen.break_down();
        assert!(overlays.show_popup(&Notification::default()).is_err());
        assert!(overlays.show_indicator(RecordingMode::Command, None).is_err());
        assert!(!exists(popup));
    }
}
