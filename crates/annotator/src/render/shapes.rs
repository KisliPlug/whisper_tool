//! Strokes, outlines and arrow heads.

use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke, StrokeDash};

use super::View;
use crate::color::StrokeColor;
use crate::geometry::{Area, Point};
use crate::item::{Item, Segment, Shape, triangle_corners};

/// The size of an arrow head, in widths of its shaft.
const HEAD_LENGTH: f64 = 9.0;
const HEAD_WIDTH: f64 = 6.0;
/// How far the tip goes beyond the end of the shaft, so that the round end of the shaft stays covered.
const TIP_BEYOND_END: f64 = 1.0;
/// Mitred corners of a rectangle are always sharp: the limit only has to exceed the square root of two.
const MITER_LIMIT: f32 = 4.0;
const DRAFT_DASHES: [f32; 2] = [8.0, 6.0];

pub(super) fn draft_dashes() -> Option<StrokeDash> {
    StrokeDash::new(DRAFT_DASHES.to_vec(), 0.0)
}

pub(super) fn draw(item: &Item, dashes: Option<StrokeDash>, view: View, target: &mut PixmapMut<'_>) {
    let paint = paint(item.style.color);
    let transform = view.transform();
    if let Some(outline) = outline(&item.shape) {
        let stroke = Stroke { dash: dashes, ..stroke(item) };
        target.stroke_path(&outline, &paint, &stroke, transform, None);
    }
    if let Some(head) = arrow_head(item).and_then(|corners| polygon(&corners)) {
        target.fill_path(&head, &paint, FillRule::Winding, transform, None);
    }
}

pub(super) fn covered_area(item: &Item) -> Area {
    // A mitred corner reaches further out than half the width, so the whole width is a safe margin.
    let strokes = item.area().grown(f64::from(item.style.width));
    let head = arrow_head(item).and_then(|corners| Area::around(&corners));
    Area::enclosing([Some(strokes), head].into_iter().flatten()).expect("the strokes have an area")
}

fn paint(color: StrokeColor) -> Paint<'static> {
    let [red, green, blue] = color.rgb();
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, u8::MAX);
    paint
}

fn stroke(item: &Item) -> Stroke {
    let (line_cap, line_join) = match item.shape {
        Shape::Pen(_) => (LineCap::Round, LineJoin::Round),
        Shape::Line(_) | Shape::Arrow(_) => (LineCap::Round, LineJoin::Miter),
        Shape::Triangle(_) => (LineCap::Butt, LineJoin::Round),
        Shape::Rectangle(_) | Shape::Ellipse(_) | Shape::Text(_) => (LineCap::Butt, LineJoin::Miter),
    };
    Stroke { width: item.style.width as f32, miter_limit: MITER_LIMIT, line_cap, line_join, dash: None }
}

/// `None` when there is nothing to draw: for a text, and for areas without any extent.
fn outline(shape: &Shape) -> Option<Path> {
    match shape {
        Shape::Pen(points) => open_line(points),
        Shape::Line(Segment { start, end }) | Shape::Arrow(Segment { start, end }) => {
            open_line(&[*start, *end])
        }
        Shape::Rectangle(area) => Some(PathBuilder::from_rect(rect(*area)?)),
        Shape::Triangle(area) => polygon(&triangle_corners(*area)),
        Shape::Ellipse(area) => PathBuilder::from_oval(rect(*area)?),
        Shape::Text(_) => None,
    }
}

fn rect(area: Area) -> Option<Rect> {
    Rect::from_xywh(area.x as f32, area.y as f32, area.width as f32, area.height as f32)
}

fn polygon(corners: &[Point]) -> Option<Path> {
    let mut path = path_through(corners);
    path.close();
    path.finish()
}

fn open_line(points: &[Point]) -> Option<Path> {
    path_through(points).finish()
}

fn path_through(points: &[Point]) -> PathBuilder {
    let mut path = PathBuilder::with_capacity(points.len() + 1, points.len());
    for (index, point) in points.iter().enumerate() {
        let (x, y) = (point.x as f32, point.y as f32);
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path
}

/// The tip and the two corners at the back; `None` for other shapes and for an arrow without a direction.
fn arrow_head(item: &Item) -> Option<[Point; 3]> {
    let Shape::Arrow(Segment { start, end }) = item.shape else {
        return None;
    };
    let length = start.distance_to(end);
    if length == 0.0 {
        return None;
    }
    let width = f64::from(item.style.width);
    let (forward_x, forward_y) = ((end.x - start.x) / length, (end.y - start.y) / length);
    let from_end = |forward: f64, sideways: f64| {
        let (forward, sideways) = (forward * width, sideways * width);
        Point::new(
            end.x + forward * forward_x - sideways * forward_y,
            end.y + forward * forward_y + sideways * forward_x,
        )
    };
    let back = TIP_BEYOND_END - HEAD_LENGTH;
    Some([from_end(TIP_BEYOND_END, 0.0), from_end(back, HEAD_WIDTH / 2.0), from_end(back, -HEAD_WIDTH / 2.0)])
}
