//! Between the numbers of the editor and those of the window toolkit.

use eframe::egui::{Pos2, Rect, pos2, vec2};

use crate::geometry::{Area, Point};

pub(super) fn rect(area: Area) -> Rect {
    Rect::from_min_size(position(area.top_left()), vec2(area.width as f32, area.height as f32))
}

pub(super) fn position(point: Point) -> Pos2 {
    pos2(point.x as f32, point.y as f32)
}

pub(super) fn point(position: Pos2) -> Point {
    Point::new(position.x.into(), position.y.into())
}

pub(super) fn area(rect: Rect) -> Area {
    Area::between(point(rect.min), point(rect.max))
}
