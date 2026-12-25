//! What helps with drawing and is never saved: grid, frames around the selection, rubber band.
//!
//! All sizes are in points of the window, so the marks look alike at every zoom.

use eframe::egui::{Color32, Painter, Rect, Shape, Stroke, StrokeKind, Vec2};

use super::theme::{ACCENT, ACCENT_FILL, WHITE, translucent};
use super::view::PictureView;
use crate::editor::{Editor, Grid};
use crate::geometry::{Area, Point};

/// How far the frames stand away from the items.
const FRAME_DISTANCE: f32 = 4.0;
const GROUP_DISTANCE: f32 = 7.0;
const HANDLE_SIZE: f32 = 9.0;
/// Below the bright lines, so that they can be seen on every picture.
const UNDERLAY: Color32 = translucent(Color32::BLACK, 50);

/// A dashed frame.
struct Frame {
    dash: f32,
    gap: f32,
    fill: Color32,
}

const ITEM: Frame = Frame { dash: 5.0, gap: 4.0, fill: Color32::TRANSPARENT };
const GROUP: Frame = Frame { dash: 9.0, gap: 5.0, fill: translucent(ACCENT, 6) };
const MARQUEE: Frame = Frame { dash: 6.0, gap: 4.0, fill: translucent(ACCENT, 14) };

/// The lines to which positions snap, on a picture of this size.
pub(super) fn paint_grid(painter: &Painter, view: PictureView, grid: Grid, (width, height): (f64, f64)) {
    let stroke = Stroke::new(1.0, translucent(ACCENT_FILL, 20));
    let visible = painter.clip_rect().intersect(view.place);
    let columns = shown_lines(grid, width, view.scale).map(|x| view.to_window(Point::new(x, 0.0)).x);
    for x in columns.filter(|x| visible.x_range().contains(*x)) {
        painter.vline(x, visible.y_range(), stroke);
    }
    let rows = shown_lines(grid, height, view.scale).map(|y| view.to_window(Point::new(0.0, y)).y);
    for y in rows.filter(|y| visible.y_range().contains(*y)) {
        painter.hline(visible.x_range(), y, stroke);
    }
}

/// Where the grid crosses a side of this length. Lines that would run into each other are thinned out evenly.
fn shown_lines(grid: Grid, length: f64, scale: f64) -> impl Iterator<Item = f64> {
    const LEAST_DISTANCE: f64 = 3.0;
    let step = (LEAST_DISTANCE / (f64::from(grid.size) * scale)).ceil() as usize;
    grid.lines(length).skip(step - 1).step_by(step)
}

pub(super) fn paint_selection(painter: &Painter, view: PictureView, editor: &Editor) {
    for item in editor.selected_items() {
        let frame = view.area_to_window(item.area()).expand(FRAME_DISTANCE);
        ITEM.paint(painter, frame);
        if item.has_corners() {
            paint_handles(painter, frame);
        }
    }
    if editor.selected_items().nth(1).is_some()
        && let Some(all) = Area::enclosing(editor.selected_items().map(|item| item.area()))
    {
        GROUP.paint(painter, view.area_to_window(all).expand(GROUP_DISTANCE));
    }
}

pub(super) fn paint_marquee(painter: &Painter, view: PictureView, area: Area) {
    MARQUEE.paint(painter, view.area_to_window(area));
}

/// They stand on the frame, so that they do not cover the item.
fn paint_handles(painter: &Painter, frame: Rect) {
    for corner in [frame.left_top(), frame.right_top(), frame.right_bottom(), frame.left_bottom()] {
        let place = Rect::from_center_size(corner, Vec2::splat(HANDLE_SIZE));
        painter.rect_filled(place.expand(1.0), 3, UNDERLAY);
        painter.rect(place, 2, WHITE, Stroke::new(1.5, ACCENT_FILL), StrokeKind::Inside);
    }
}

impl Frame {
    fn paint(&self, painter: &Painter, place: Rect) {
        painter.rect_filled(place, 0, self.fill);
        painter.rect_stroke(place, 0, Stroke::new(2.0, UNDERLAY), StrokeKind::Middle);
        let outline = [
            place.left_top(),
            place.right_top(),
            place.right_bottom(),
            place.left_bottom(),
            place.left_top(),
        ];
        painter.extend(Shape::dashed_line(&outline, Stroke::new(1.5, ACCENT), self.dash, self.gap));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_shows_the_step_that_is_set() {
        let shown =
            |size, scale| -> Vec<_> { shown_lines(Grid { size, snapping: true }, 100.0, scale).collect() };
        assert_eq!(shown(20, 1.0), [20.0, 40.0, 60.0, 80.0]);
        assert_eq!(shown(20, 0.24), [20.0, 40.0, 60.0, 80.0]);
        // They would be only one point apart.
        assert_eq!(shown(5, 0.2), [15.0, 30.0, 45.0, 60.0, 75.0, 90.0]);
    }
}
