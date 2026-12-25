//! Which part of the picture the window shows.

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{Pos2, Rect, Vec2, vec2};

use super::convert::{self, point};
use super::layout::StageLayout;
use crate::geometry::{Area, Point};
use crate::shortcuts::Movement;

/// Where the picture is, and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PictureView {
    /// The place of the whole picture. Parts of it may be scrolled out of sight.
    pub(super) place: Rect,
    /// Points of the window per picture pixel.
    pub(super) scale: f64,
}

impl PictureView {
    /// With two decimals. More of them would only show how positions are rounded on the way here.
    pub(super) fn to_picture(self, position: Pos2) -> Point {
        let offset = point(position).offset_from(point(self.place.min));
        let rounded = |distance: f64| (distance / self.scale * 100.0).round() / 100.0;
        Point::new(rounded(offset.x), rounded(offset.y))
    }

    pub(super) fn to_window(self, place: Point) -> Pos2 {
        let scaled = |distance: f64| (distance * self.scale) as f32;
        self.place.min + Vec2::new(scaled(place.x), scaled(place.y))
    }

    pub(super) fn area_to_window(self, area: Area) -> Rect {
        Rect::from_two_pos(
            self.to_window(area.top_left()),
            self.to_window(Point::new(area.right(), area.bottom())),
        )
    }
}

/// What the user sees of the picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct StageView {
    /// The part of the window that is scrolled, without the scroll bars.
    pub(super) visible: Rect,
    pub(super) layout: StageLayout,
    pub(super) picture: PictureView,
    pub(super) scroll: Vec2,
}

impl StageView {
    /// `scale` is in points per picture pixel, and so is `picture` at a scale of 1. The nearest possible
    /// `scroll` is used.
    pub(super) fn new(stage: Rect, picture: (f64, f64), scale: f64, scroll: Vec2) -> Self {
        let size = (picture.0 * scale, picture.1 * scale);
        let layout = StageLayout::new((stage.width().into(), stage.height().into()), size);
        let visible = Rect::from_min_size(stage.min, vec2(layout.visible.0 as f32, layout.visible.1 as f32));
        let scroll = scroll.clamp(Vec2::ZERO, largest_scroll(&layout));
        let place = convert::rect(layout.picture()).translate(visible.min.to_vec2() - scroll);
        Self { visible, layout, picture: PictureView { place, scale }, scroll }
    }

    /// Every pixel of the picture is a pixel of the screen at 100 %.
    pub(super) fn on_whole_pixels(mut self, pixels_per_point: f32) -> Self {
        let PictureView { place, .. } = self.picture;
        let corner = place.min.round_to_pixels(pixels_per_point);
        self.picture.place = Rect::from_min_size(corner, place.size());
        self
    }

    pub(super) fn largest_scroll(&self) -> Vec2 {
        largest_scroll(&self.layout)
    }

    /// How far to scroll after the scale has changed, so that this place of the window shows the same part of
    /// the picture as before.
    pub(super) fn scroll_to_keep(&self, position: Pos2, before: &Self) -> Vec2 {
        let growth = (self.picture.scale / before.picture.scale) as f32;
        let from_corner = (position - before.picture.place.min) * growth;
        let corner = position - from_corner;
        self.scroll + (self.picture.place.min - corner)
    }

    /// How far to scroll after one of these keys.
    pub(super) fn scroll_after(&self, movement: Movement) -> Vec2 {
        const STEP: f32 = 40.0;
        // A part of what was seen before stays visible.
        let page = self.visible.height() * 0.875;
        let largest = self.largest_scroll();
        let scroll = match movement {
            Movement::Left => self.scroll - vec2(STEP, 0.0),
            Movement::Right => self.scroll + vec2(STEP, 0.0),
            Movement::Up => self.scroll - vec2(0.0, STEP),
            Movement::Down => self.scroll + vec2(0.0, STEP),
            Movement::PageUp => self.scroll - vec2(0.0, page),
            Movement::PageDown => self.scroll + vec2(0.0, page),
            Movement::Start => vec2(self.scroll.x, 0.0),
            Movement::End => vec2(self.scroll.x, largest.y),
        };
        scroll.clamp(Vec2::ZERO, largest)
    }
}

fn largest_scroll(layout: &StageLayout) -> Vec2 {
    let (x, y) = layout.largest_scroll();
    vec2(x as f32, y as f32)
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    const STAGE: Rect = Rect { min: pos2(56.0, 0.0), max: pos2(812.0, 685.0) };
    const PICTURE: (f64, f64) = (1200.0, 900.0);

    #[test]
    fn the_place_under_the_pointer_stays_when_the_zoom_changes() {
        let before = StageView::new(STAGE, PICTURE, 1.0, vec2(150.0, 100.0));
        for (position, scale) in
            [(pos2(400.0, 300.0), 1.12), (pos2(700.0, 80.0), 2.0), (pos2(300.0, 500.0), 0.9)]
        {
            let after = StageView::new(STAGE, PICTURE, scale, before.scroll);
            let scroll = after.scroll_to_keep(position, &before);
            let after = StageView::new(STAGE, PICTURE, scale, scroll);
            let moved = before.picture.to_picture(position).distance_to(after.picture.to_picture(position));
            assert!(moved < 0.1, "{position} at {scale}: {moved}");
        }
    }

    #[test]
    fn the_view_never_leaves_the_picture() {
        let view = StageView::new(STAGE, PICTURE, 1.0, vec2(9000.0, -50.0));
        // Margins, and the scroll bars.
        assert_eq!(view.scroll, vec2(1236.0 - 744.0, 0.0));
        assert_eq!(view.scroll_after(Movement::Right), view.scroll);
        assert_eq!(view.scroll_after(Movement::End), view.largest_scroll());
        assert_eq!(view.scroll_after(Movement::Down).y, 40.0);
        assert_eq!(view.scroll_after(Movement::PageDown).y, view.largest_scroll().y);
    }
}
