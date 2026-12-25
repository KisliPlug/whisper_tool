//! Sliders and grid.

use tool_annotator::editor::{FONT_SIZES, GRID_SIZES, Grid, STROKE_WIDTHS};

use crate::recorded::{cases, list, number, whole};

#[test]
fn a_slider_reaches_every_value_and_no_other() {
    for scale in [STROKE_WIDTHS, FONT_SIZES, GRID_SIZES] {
        assert_eq!(scale.at(0.0), scale.lowest);
        assert_eq!(scale.at(1.0), scale.highest);
        for value in (scale.lowest..=scale.highest).step_by(scale.step as usize) {
            assert_eq!(scale.at(scale.place_of(value)), value, "{scale:?}");
        }
    }
}

#[test]
fn the_pointer_may_leave_the_slider() {
    assert_eq!(STROKE_WIDTHS.at(-0.5), 1);
    assert_eq!(STROKE_WIDTHS.at(1.5), 40);
}

#[test]
fn steps_end_at_the_limits() {
    assert_eq!((FONT_SIZES.below(20), FONT_SIZES.above(20)), (18, 22));
    assert_eq!((FONT_SIZES.below(10), FONT_SIZES.above(96)), (10, 96));
}

#[test]
fn grid_lines_stay_between_the_edges() {
    for case in cases("grid_overlay") {
        let grid = Grid { size: whole(&case.input["size"]), snapping: true };
        for (side, direction) in [("width", "x"), ("height", "y")] {
            let lines: Vec<f64> = grid.lines(number(&case.input[side])).collect();
            let expected: Vec<f64> = list(&case.output[direction]).iter().map(number).collect();
            assert_eq!(lines, expected, "case {}, {side}", case.index);
        }
    }
}
