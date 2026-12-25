//! History of the microphone level and the shape that shows it.

use std::collections::VecDeque;

use super::layout::Size;

pub const COLUMNS: usize = 60;
/// Points of the curve per corner of the outline.
pub const CURVE_STEPS: usize = 24;

const FLOOR_DECIBELS: f64 = -55.0;
const CEILING_DECIBELS: f64 = -8.0;
const SILENCE: f64 = 1e-5;
/// Below 1 it makes quiet speech look louder.
const GAMMA: f64 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The latest levels, oldest first.
pub struct LevelMeter {
    levels: VecDeque<f64>,
}

impl Default for LevelMeter {
    fn default() -> Self {
        Self { levels: VecDeque::from([0.0; COLUMNS]) }
    }
}

impl LevelMeter {
    /// Adds a column. Half of its height comes from the column before it, which smooths the picture.
    pub fn push(&mut self, level: f64) {
        // Anything else would stay in the history until the meter closes.
        let level = if level.is_finite() { level } else { 0.0 };
        let smoothed = self.newest() * 0.5 + level * 0.5;
        self.levels.pop_front();
        self.levels.push_back(smoothed);
    }

    pub fn newest(&self) -> f64 {
        self.levels.back().copied().unwrap_or(0.0)
    }

    /// Edge of the shape on an area of this size, ready for drawing.
    pub fn curve(&self, area: Size) -> Vec<Point> {
        smooth_closed(&self.outline(area))
    }

    /// Corners of the shape: the upper edge from left to right, then the lower edge back.
    pub fn outline(&self, area: Size) -> Vec<Point> {
        let distance = f64::from(area.width) / (COLUMNS - 1) as f64;
        let middle = f64::from(area.height / 2);
        let columns = self.levels.iter().enumerate();
        let columns: Vec<_> = columns
            .map(|(index, level)| (index as f64 * distance, half_height(*level, area.height)))
            .collect();
        let upper = columns.iter().map(|&(x, half)| Point { x, y: middle - half });
        let lower = columns.iter().rev().map(|&(x, half)| Point { x, y: middle + half });
        upper.chain(lower).collect()
    }
}

/// How far a column reaches up and down from the middle, at least one pixel.
pub fn half_height(level: f64, area_height: i32) -> f64 {
    const MARGIN: i32 = 2;
    if level <= SILENCE {
        return 1.0;
    }
    let decibels = 20.0 * level.log10();
    let share = ((decibels - FLOOR_DECIBELS) / (CEILING_DECIBELS - FLOOR_DECIBELS)).clamp(0.0, 1.0);
    let tallest = f64::from(area_height - 2 * MARGIN) / 2.0;
    (share.powf(GAMMA) * tallest).max(1.0)
}

/// Rounds the corners of a closed outline: the curve touches the middle of every edge.
pub fn smooth_closed(corners: &[Point]) -> Vec<Point> {
    let count = corners.len();
    let mut curve = Vec::with_capacity(count * CURVE_STEPS);
    for (index, &corner) in corners.iter().enumerate() {
        let start = midpoint(corners[(index + count - 1) % count], corner);
        let end = midpoint(corner, corners[(index + 1) % count]);
        let points = (1..=CURVE_STEPS).map(|step| step as f64 / CURVE_STEPS as f64);
        curve.extend(points.map(|progress| bend(start, corner, end, progress)));
    }
    curve
}

fn midpoint(left: Point, right: Point) -> Point {
    Point { x: (left.x + right.x) / 2.0, y: (left.y + right.y) / 2.0 }
}

/// A quadratic Bézier curve that `corner` pulls towards itself.
fn bend(start: Point, corner: Point, end: Point, progress: f64) -> Point {
    let rest = 1.0 - progress;
    let blend = |start: f64, corner: f64, end: f64| {
        rest * rest * start + 2.0 * progress * rest * corner + progress * progress * end
    };
    Point { x: blend(start.x, corner.x, end.x), y: blend(start.y, corner.y, end.y) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_level_counts_as_silence() {
        for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut meter = LevelMeter::default();
            meter.push(0.5);
            meter.push(broken);
            assert_eq!(meter.newest(), 0.125);
            meter.push(0.375);
            assert_eq!(meter.newest(), 0.25);
        }
    }

    #[test]
    fn old_columns_leave_the_history() {
        let mut meter = LevelMeter::default();
        meter.push(1.0);
        (0..COLUMNS).for_each(|_| meter.push(0.0));
        assert_eq!(meter.levels.len(), COLUMNS);
        assert!(meter.levels.iter().all(|level| *level <= 0.25), "{:?}", meter.levels);
    }
}
