//! The picture inside of what is scrolled.

use crate::geometry::Area;

/// Free space around the picture.
pub const PICTURE_MARGIN: f64 = 18.0;
/// The room that a scroll bar takes.
pub const SCROLL_BAR: f64 = 12.0;

/// How a picture lies on the stage. Sizes are pairs of width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageLayout {
    /// Of the stage without scroll bars.
    pub visible: (f64, f64),
    /// The picture with its margin.
    pub scrolled: (f64, f64),
    /// Whether there is more to see to the right, and further down.
    pub has_more: (bool, bool),
    picture: (f64, f64),
}

impl StageLayout {
    /// `stage` and `picture` in points of the window.
    pub fn new(stage: (f64, f64), picture: (f64, f64)) -> Self {
        /// A picture that just fits may seem larger after some calculating.
        const TOLERANCE: f64 = 0.01;
        let scrolled = (picture.0 + 2.0 * PICTURE_MARGIN, picture.1 + 2.0 * PICTURE_MARGIN);
        let is_too_wide = |room: f64| scrolled.0 > room + TOLERANCE;
        let is_too_high = |room: f64| scrolled.1 > room + TOLERANCE;
        // The bar for one direction takes room from the other one.
        let wide = is_too_wide(stage.0);
        let high = is_too_high(if wide { stage.1 - SCROLL_BAR } else { stage.1 });
        let wide = wide || high && is_too_wide(stage.0 - SCROLL_BAR);
        let without_bar = |room: f64, has_bar: bool| if has_bar { room - SCROLL_BAR } else { room };
        let visible = (without_bar(stage.0, high), without_bar(stage.1, wide));
        Self { visible, scrolled, has_more: (wide, high), picture }
    }

    /// The largest size of a picture for which nothing has to be scrolled.
    pub fn room_for_picture(stage: (f64, f64)) -> (f64, f64) {
        (stage.0 - 2.0 * PICTURE_MARGIN, stage.1 - 2.0 * PICTURE_MARGIN)
    }

    /// The place of the picture inside of what is scrolled. Where it does not need all of the visible part, it
    /// stands in the middle.
    pub fn picture(&self) -> Area {
        let start = |picture: f64, visible: f64| ((visible - picture) / 2.0).max(PICTURE_MARGIN);
        let (width, height) = self.picture;
        Area::new(start(width, self.visible.0), start(height, self.visible.1), width, height)
    }

    pub fn largest_scroll(&self) -> (f64, f64) {
        let rest = |scrolled: f64, visible: f64| (scrolled - visible).max(0.0);
        (rest(self.scrolled.0, self.visible.0), rest(self.scrolled.1, self.visible.1))
    }
}
