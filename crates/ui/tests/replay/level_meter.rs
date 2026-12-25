//! The wave of the recording indicator in numbers.

use serde_json::Value;
use tool_fixtures::Case;
use tool_ui::overlay::level_meter::{CURVE_STEPS, LevelMeter, Point, half_height, smooth_closed};

use crate::replay::support::{list, number, replay, size, whole_number};

const TOLERANCE: f64 = 1e-9;

fn points(value: &Value) -> Vec<Point> {
    list(value).iter().map(point).collect()
}

fn point(value: &Value) -> Point {
    Point { x: number(&value[0]), y: number(&value[1]) }
}

fn largest_distance(left: &[Point], right: &[Point]) -> f64 {
    assert_eq!(left.len(), right.len());
    let distance = |(left, right): (&Point, &Point)| (left.x - right.x).abs().max((left.y - right.y).abs());
    left.iter().zip(right).map(distance).fold(0.0, f64::max)
}

const BROKEN_LEVEL: &str = "a broken level counts as silence before it reaches the wave";
const CHANGED_LEVELS: &[(usize, &str)] = &[(27, BROKEN_LEVEL), (28, BROKEN_LEVEL)];
const CHANGED_SEQUENCES: &[(usize, &str)] = &[(11, BROKEN_LEVEL), (12, BROKEN_LEVEL)];

#[test]
fn levels_have_the_recorded_height() {
    replay("level_to_bar", CHANGED_LEVELS, |Case { index, input, output }| {
        let height = whole_number(&input["canvas_height"]);
        let middle = f64::from(height / 2);
        let half = half_height(number(&input["level"]), height);
        assert!((middle - half - number(&output["y_top"])).abs() < TOLERANCE, "case {index}: {half}");
        assert!((middle + half - number(&output["y_bottom"])).abs() < TOLERANCE, "case {index}: {half}");
    });
}

#[test]
fn a_series_of_levels_has_the_recorded_shape() {
    replay("level_meter_sequences", CHANGED_SEQUENCES, |Case { index, input, output }| {
        let mut meter = LevelMeter::default();
        for (level, smoothed) in list(&input["levels"]).iter().zip(list(&output["smoothed"])) {
            // A text stands for a microphone that has failed, which counts as silence.
            meter.push(level.as_f64().unwrap_or(0.0));
            assert!((meter.newest() - number(smoothed)).abs() < TOLERANCE, "case {index}");
        }
        let distance = largest_distance(&meter.outline(size(&input["canvas"])), &points(&output["polygon"]));
        assert!(distance < TOLERANCE, "case {index}: {distance}");
    });
}

/// The recorded curve has cubic segments with rounded numbers.
fn sample_cubic_segments(start: Point, segments: &[Value]) -> Vec<Point> {
    let mut start = start;
    let mut samples = Vec::new();
    for segment in segments {
        let [first, second, end] = points(segment)[..] else { panic!("{segment} has not three points") };
        samples.extend((1..=CURVE_STEPS).map(|step| {
            let progress = step as f64 / CURVE_STEPS as f64;
            let rest = 1.0 - progress;
            let blend = |start: f64, first: f64, second: f64, end: f64| {
                rest.powi(3) * start
                    + 3.0 * rest.powi(2) * progress * first
                    + 3.0 * rest * progress.powi(2) * second
                    + progress.powi(3) * end
            };
            Point { x: blend(start.x, first.x, second.x, end.x), y: blend(start.y, first.y, second.y, end.y) }
        }));
        start = end;
    }
    samples
}

#[test]
fn corners_are_rounded_as_recorded() {
    replay("polygon_smoothing", &[], |Case { index, input, output }| {
        let recorded = sample_cubic_segments(point(&output["start"]), list(&output["curves"]));
        let distance = largest_distance(&smooth_closed(&points(&input["polygon"])), &recorded);
        assert!(distance < 0.06, "case {index}: {distance}");
    });
}
