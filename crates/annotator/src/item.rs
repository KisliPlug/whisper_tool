//! One drawn thing: a stroke, a shape or a text.

use std::f64::consts::TAU;
use std::sync::Arc;

use crate::color::StrokeColor;
use crate::geometry::{Area, Offset, Point};

/// How far from a pen stroke, from its edge, a press still picks it.
const PEN_REACH: f64 = 5.0;
const LINE_REACH: f64 = 6.0;
const AREA_REACH: f64 = 5.0;
/// Half the side of the square around a corner that starts a resize.
const CORNER_REACH: f64 = 10.0;
/// No side of an item gets shorter than this by resizing.
const SHORTEST_SIDE: f64 = 20.0;

/// A press need not be exact. All distances here are meant for a picture in its own size, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach(f64);

impl Default for Reach {
    fn default() -> Self {
        Self(1.0)
    }
}

impl Reach {
    /// For a picture that is shown with this many points per pixel. A small one would need a steady hand.
    pub fn at_scale(scale: f64) -> Self {
        const SMALLEST_SCALE: f64 = 0.8;
        Self((SMALLEST_SCALE / scale).max(1.0))
    }

    pub(crate) fn of(self, distance: f64) -> f64 {
        self.0 * distance
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteId(pub u32);

/// What the settings give to every new item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: StrokeColor,
    /// Width of the strokes in picture pixels.
    pub width: u32,
    /// Size of the text in picture pixels.
    pub font_size: u32,
}

impl Default for Style {
    fn default() -> Self {
        Self { color: StrokeColor::Red, width: 4, font_size: 20 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub note: NoteId,
    pub style: Style,
    pub shape: Shape,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// At least two points. Shared, because the undo history copies all items.
    Pen(Arc<[Point]>),
    Line(Segment),
    /// The head is at the end.
    Arrow(Segment),
    Rectangle(Area),
    Triangle(Area),
    Ellipse(Area),
    Text(TextBox),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: Point,
    pub end: Point,
}

impl Segment {
    pub fn length(self) -> f64 {
        self.start.distance_to(self.end)
    }

    fn moved_by(self, offset: Offset) -> Self {
        Self { start: self.start.moved_by(offset), end: self.end.moved_by(offset) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextBox {
    pub area: Area,
    pub text: String,
}

/// In the order in which a press looks for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn of(self, area: Area) -> Point {
        let x = if self.is_left() { area.x } else { area.right() };
        let y = if self.is_top() { area.y } else { area.bottom() };
        Point::new(x, y)
    }

    fn is_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }
}

impl Item {
    /// The rectangle around the item, without the width of its stroke.
    pub fn area(&self) -> Area {
        match &self.shape {
            Shape::Pen(points) => Area::around(points).expect("a pen stroke has points"),
            Shape::Line(segment) | Shape::Arrow(segment) => Area::between(segment.start, segment.end),
            Shape::Rectangle(area) | Shape::Triangle(area) | Shape::Ellipse(area) => *area,
            Shape::Text(text) => text.area,
        }
    }

    /// Whether a press at this point picks the item. Areas count with their empty middle.
    pub fn is_hit(&self, point: Point, reach: Reach) -> bool {
        let width = f64::from(self.style.width);
        match &self.shape {
            Shape::Pen(points) => is_near(point, points, width + reach.of(PEN_REACH)),
            Shape::Line(line) | Shape::Arrow(line) => {
                is_near(point, &[line.start, line.end], width + reach.of(LINE_REACH))
            }
            _ => self.area().contains(point, reach.of(AREA_REACH)),
        }
    }

    /// Whether its line covers this point. A text has none, and the head of an arrow does not count.
    pub fn has_stroke_at(&self, point: Point) -> bool {
        let half_width = f64::from(self.style.width) / 2.0;
        match &self.shape {
            Shape::Pen(points) => is_near(point, points, half_width),
            Shape::Line(line) | Shape::Arrow(line) => is_near(point, &[line.start, line.end], half_width),
            Shape::Rectangle(area) => is_near(point, &area.outline(), half_width),
            Shape::Triangle(area) => {
                let [top, right, left] = triangle_corners(*area);
                is_near(point, &[top, right, left, top], half_width)
            }
            Shape::Ellipse(area) => is_near(point, &ellipse_outline(*area), half_width),
            Shape::Text(_) => false,
        }
    }

    /// Strokes and lines have no corners to resize them with.
    pub fn has_corners(&self) -> bool {
        !matches!(self.shape, Shape::Pen(_) | Shape::Line(_) | Shape::Arrow(_))
    }

    pub fn corner_at(&self, point: Point, reach: Reach) -> Option<Corner> {
        if !self.has_corners() {
            return None;
        }
        let (area, reach) = (self.area(), reach.of(CORNER_REACH));
        Corner::ALL.into_iter().find(|corner| {
            let place = corner.of(area);
            (point.x - place.x).abs() <= reach && (point.y - place.y).abs() <= reach
        })
    }

    pub fn is_text(&self) -> bool {
        matches!(self.shape, Shape::Text(_))
    }

    #[must_use]
    pub fn moved_by(&self, offset: Offset) -> Self {
        let shape = match &self.shape {
            Shape::Pen(points) => Shape::Pen(points.iter().map(|point| point.moved_by(offset)).collect()),
            Shape::Line(segment) => Shape::Line(segment.moved_by(offset)),
            Shape::Arrow(segment) => Shape::Arrow(segment.moved_by(offset)),
            other => other.with_area(self.area().moved_by(offset)),
        };
        Self { shape, ..self.clone() }
    }

    /// The item after one of its corners was dragged to `position`. Items without corners stay as they are.
    #[must_use]
    pub fn resized(&self, corner: Corner, position: Point) -> Self {
        Self { shape: self.shape.with_area(resized(self.area(), corner, position)), ..self.clone() }
    }
}

impl Shape {
    fn with_area(&self, area: Area) -> Self {
        match self {
            Self::Rectangle(_) => Self::Rectangle(area),
            Self::Triangle(_) => Self::Triangle(area),
            Self::Ellipse(_) => Self::Ellipse(area),
            Self::Text(text) => Self::Text(TextBox { area, text: text.text.clone() }),
            Self::Pen(_) | Self::Line(_) | Self::Arrow(_) => self.clone(),
        }
    }
}

/// Whether the line through all these points comes this near.
fn is_near(point: Point, line: &[Point], distance: f64) -> bool {
    line.windows(2).any(|pair| point.distance_to_segment(pair[0], pair[1]) <= distance)
}

/// With corners, but close enough to the curve.
fn ellipse_outline(area: Area) -> Vec<Point> {
    const CORNERS: u32 = 96;
    let (center, width, height) = (area.center(), area.width / 2.0, area.height / 2.0);
    let corner = |index: u32| {
        let (sine, cosine) = (f64::from(index) / f64::from(CORNERS) * TAU).sin_cos();
        Point::new(center.x + cosine * width, center.y + sine * height)
    };
    (0..=CORNERS).map(corner).collect()
}

/// The corners of the triangle inside an area: the tip, bottom right, bottom left.
pub fn triangle_corners(area: Area) -> [Point; 3] {
    [
        Point::new(area.x + area.width / 2.0, area.y),
        Point::new(area.right(), area.bottom()),
        Point::new(area.x, area.bottom()),
    ]
}

fn resized(area: Area, corner: Corner, position: Point) -> Area {
    let mut resized = area;
    if corner.is_top() {
        resized.height += area.y - position.y;
        resized.y = position.y;
    } else {
        resized.height = position.y - area.y;
    }
    if corner.is_left() {
        resized.width += area.x - position.x;
        resized.x = position.x;
    } else {
        resized.width = position.x - area.x;
    }
    let resized = resized.normalized();
    Area { width: resized.width.max(SHORTEST_SIDE), height: resized.height.max(SHORTEST_SIDE), ..resized }
}
