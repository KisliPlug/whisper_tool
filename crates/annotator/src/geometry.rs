//! Positions and rectangles in pixels of the picture.

/// May be fractional, and may lie outside of the picture: a drag goes on beyond its edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance_to(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn moved_by(self, offset: Offset) -> Self {
        Self::new(self.x + offset.x, self.y + offset.y)
    }

    pub fn offset_from(self, origin: Self) -> Offset {
        Offset { x: self.x - origin.x, y: self.y - origin.y }
    }

    /// Distance to the nearest point of the straight line between `start` and `end`.
    pub fn distance_to_segment(self, start: Self, end: Self) -> f64 {
        let Offset { x, y } = end.offset_from(start);
        let length_squared = x * x + y * y;
        if length_squared == 0.0 {
            return self.distance_to(start);
        }
        let along = ((self.x - start.x) * x + (self.y - start.y) * y) / length_squared;
        let along = along.clamp(0.0, 1.0);
        self.distance_to(Self::new(start.x + along * x, start.y + along * y))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    /// A part of this area. Its corner is measured from the corner of the whole.
    pub const fn part(self, (x, y): (f64, f64), (width, height): (f64, f64)) -> Self {
        Self::new(self.x + x, self.y + y, width, height)
    }

    /// The rectangle with these two corners, in any order.
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(a.x, a.y, b.x - a.x, b.y - a.y).normalized()
    }

    /// The smallest rectangle around all points; `None` without points.
    pub fn around(points: &[Point]) -> Option<Self> {
        Self::enclosing(points.iter().map(|point| Self::new(point.x, point.y, 0.0, 0.0)))
    }

    /// The smallest rectangle around all areas; `None` without areas.
    pub fn enclosing(areas: impl Iterator<Item = Self>) -> Option<Self> {
        let edges = areas.map(|area| [area.x, area.y, area.right(), area.bottom()]);
        let [left, top, right, bottom] = edges.reduce(|all, one| {
            [all[0].min(one[0]), all[1].min(one[1]), all[2].max(one[2]), all[3].max(one[3])]
        })?;
        Some(Self::new(left, top, right - left, bottom - top))
    }

    /// The same rectangle with a width and a height that are not negative.
    pub fn normalized(self) -> Self {
        Self {
            x: self.x.min(self.right()),
            y: self.y.min(self.bottom()),
            width: self.width.abs(),
            height: self.height.abs(),
        }
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub fn top_left(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// All corners clockwise, and the first one again.
    pub fn outline(self) -> [Point; 5] {
        let first = self.top_left();
        let (right, bottom) = (self.right(), self.bottom());
        [first, Point::new(right, first.y), Point::new(right, bottom), Point::new(first.x, bottom), first]
    }

    pub fn moved_by(self, offset: Offset) -> Self {
        Self { x: self.x + offset.x, y: self.y + offset.y, ..self }
    }

    pub fn grown(self, margin: f64) -> Self {
        Self::new(self.x - margin, self.y - margin, self.width + 2.0 * margin, self.height + 2.0 * margin)
    }

    /// Whether the point is inside or at most `margin` away from an edge.
    pub fn contains(self, point: Point, margin: f64) -> bool {
        point.x >= self.x - margin
            && point.x <= self.right() + margin
            && point.y >= self.y - margin
            && point.y <= self.bottom() + margin
    }

    /// Common edges count.
    pub fn touches(self, other: Self) -> bool {
        self.right() >= other.x
            && other.right() >= self.x
            && self.bottom() >= other.y
            && other.bottom() >= self.y
    }
}

/// Halves go up, also below zero: the rounding of every number that leaves the editor.
pub fn round_half_up(value: f64) -> f64 {
    let below = value.floor();
    // Adding a half before rounding would itself be rounded, and lift numbers just below a half.
    if value - below >= 0.5 { below + 1.0 } else { below }
}
