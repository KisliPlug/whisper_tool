//! Screenshots: the screen is frozen first, then the user marks a region of the picture.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tool_core::activity_log::ActivityLog;
use tool_core::screen::{Rect, ScreenError, Screenshot, ScreenshotSource};
use tool_os::windows::MemoryBitmap;

use crate::cancellation::Cancellation;
use crate::canvas::Background;
use crate::desktop::{desktop_area, picture_of_screen};
use crate::geometry::visible_part;
use crate::picker_window::pick_region;
use crate::pixels::cut_out;

pub(crate) struct FrozenScreen {
    cancellation: Cancellation,
    log: Arc<dyn ActivityLog>,
}

impl FrozenScreen {
    pub(crate) fn new(log: Arc<dyn ActivityLog>) -> Self {
        Self { cancellation: Cancellation::default(), log }
    }
}

impl ScreenshotSource for FrozenScreen {
    fn take(&self) -> Result<Option<Screenshot>, ScreenError> {
        let selection = self.cancellation.begin()?;
        let start = Instant::now();
        let desktop = desktop_area()?;
        // The picture comes first: open menus and tooltips close as soon as the picker has the keyboard.
        let screen = Rc::new(picture_of_screen(desktop)?);
        self.log.info(&frozen(desktop, start.elapsed()));
        let region = pick_region(desktop, Background::Frozen(screen.clone()), &selection)?;
        region.map(|region| screenshot_of(&screen, desktop, region)).transpose()
    }

    fn cancel(&self) {
        self.cancellation.cancel();
    }
}

/// For the log.
fn frozen(desktop: Rect, duration: Duration) -> String {
    let Rect { width, height, .. } = desktop;
    let milliseconds = duration.as_secs_f64() * 1000.0;
    format!("SHOT_FROZEN  | {width}x{height} desktop snapshot in {milliseconds:.0} ms")
}

fn screenshot_of(screen: &MemoryBitmap, desktop: Rect, region: Rect) -> Result<Screenshot, ScreenError> {
    let part = visible_part(desktop, region)
        .ok_or_else(|| ScreenError::new("the selected region is outside of the screen"))?;
    Ok(Screenshot { image: cut_out(screen.pixels(), screen.width(), part), region })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Rect = Rect { x: -2, y: 5, width: 4, height: 3 };

    fn screen() -> MemoryBitmap {
        let mut screen = MemoryBitmap::new(DESKTOP.width, DESKTOP.height).unwrap();
        for (index, pixel) in screen.pixels_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *pixel = [0, 0, index as u8, 0xff];
        }
        screen
    }

    #[test]
    fn screenshot_shows_the_region_undimmed() {
        let region = Rect { x: -1, y: 6, width: 2, height: 2 };
        let screenshot = screenshot_of(&screen(), DESKTOP, region).unwrap();
        assert_eq!(screenshot.region, region);
        assert_eq!((screenshot.image.width, screenshot.image.height), (2, 2));
        assert_eq!(screenshot.image.pixels, [5, 0, 0, 6, 0, 0, 9, 0, 0, 10, 0, 0]);
    }

    #[test]
    fn the_log_tells_the_size_and_the_duration() {
        let line = frozen(DESKTOP, Duration::from_micros(12_400));
        assert_eq!(line, "SHOT_FROZEN  | 4x3 desktop snapshot in 12 ms");
    }

    #[test]
    fn region_outside_of_the_screen_is_an_error() {
        let region = Rect { x: 2, y: 5, width: 5, height: 5 };
        assert!(screenshot_of(&screen(), DESKTOP, region).is_err());
    }
}
