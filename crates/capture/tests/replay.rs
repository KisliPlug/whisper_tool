//! Replays recorded behaviour: regions, pixels and the reactions of a picker.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use tool_capture::geometry::{PicturePart, Point, region_between, strips_around, visible_part};
use tool_capture::pixels::{dim, rgb_from_gdi};
use tool_capture::selection::{Reaction, Selection};
use tool_core::screen::Rect;
use tool_fixtures::{Case, load};

const CLIPPED: &str = "a region that begins outside of the desktop is clipped instead of shifted";
const CHANGED_PARTS: &[(usize, &str)] = &[
    (3, CLIPPED),
    (7, CLIPPED),
    (23, CLIPPED),
    (27, CLIPPED),
    (43, CLIPPED),
    (47, CLIPPED),
    (63, CLIPPED),
    (67, CLIPPED),
    (83, CLIPPED),
    (87, CLIPPED),
];

const THIRD_PRESS: &str = "a third press while the picker closes no longer cancels the selection";
const CHANGED_SELECTIONS: &[(usize, &str)] = &[(10, THIRD_PRESS), (11, THIRD_PRESS)];

fn cases(name: &str) -> Vec<Case> {
    load(env!("CARGO_MANIFEST_DIR"), name)
}

/// Compares a result with the recorded one. An intended change must really be one.
fn check<T: PartialEq + std::fmt::Debug>(index: usize, changed: &[(usize, &str)], actual: &T, recorded: &T) {
    match changed.iter().find(|(changed, _)| *changed == index) {
        None => assert_eq!(actual, recorded, "case {index}"),
        Some((_, reason)) => assert_ne!(actual, recorded, "case {index} is as before, but: {reason}"),
    }
}

fn signed(value: &Value) -> i32 {
    i32::try_from(value.as_i64().unwrap()).unwrap()
}

fn unsigned(value: &Value) -> u32 {
    u32::try_from(value.as_u64().unwrap()).unwrap()
}

fn point(x: &Value, y: &Value) -> Point {
    Point { x: signed(x), y: signed(y) }
}

/// A region with the keys `x`, `y`, `w` and `h`.
fn region(value: &Value) -> Rect {
    Rect {
        x: signed(&value["x"]),
        y: signed(&value["y"]),
        width: unsigned(&value["w"]),
        height: unsigned(&value["h"]),
    }
}

fn optional_region(value: &Value) -> Option<Rect> {
    (!value.is_null()).then(|| region(value))
}

/// A desktop with the keys `left`, `top`, `width` and `height`.
fn desktop(value: &Value) -> Rect {
    Rect {
        x: signed(&value["left"]),
        y: signed(&value["top"]),
        width: unsigned(&value["width"]),
        height: unsigned(&value["height"]),
    }
}

#[test]
fn two_corners_make_a_region() {
    for Case { index, input, output } in cases("region_from_points") {
        let corner = |name: &str| point(&input[name][0], &input[name][1]);
        let actual = region_between(corner("first"), corner("second"));
        assert_eq!(actual, optional_region(&output), "case {index}");
    }
}

#[test]
fn region_is_cut_out_of_the_desktop() {
    for Case { index, input, output } in cases("crop_rect") {
        let actual = visible_part(desktop(&input["monitor"]), region(&input["region"]));
        let bounds = &output["bounds"];
        let recorded = (output["empty"] == false).then(|| PicturePart {
            left: unsigned(&bounds["left"]),
            top: unsigned(&bounds["top"]),
            width: unsigned(&output["size"]["width"]),
            height: unsigned(&output["size"]["height"]),
        });
        check(index, CHANGED_PARTS, &actual, &recorded);
    }
}

#[test]
fn background_is_darkened() {
    let case = cases("dim_table").remove(0);
    let bytes = |values: &Value| -> Vec<u8> { serde_json::from_value(values.clone()).unwrap() };
    let actual: Vec<u8> = bytes(&case.input).into_iter().map(dim).collect();
    assert_eq!(actual.len(), 256);
    assert_eq!(actual, bytes(&case.output));
}

#[test]
fn border_lies_around_the_region() {
    for Case { index, input, output } in cases("border_strips") {
        let actual = strips_around(region(&input), 4)
            .map(|strip| format!("{}x{}+{}+{}", strip.width, strip.height, strip.x, strip.y));
        assert_eq!(json!(actual), output["geometry_top_bottom_left_right"], "case {index}");
    }
}

#[test]
fn captured_pixels_become_rgb() {
    for Case { index, input, output } in cases("bgra_to_rgb") {
        let bytes = |value: &Value| BASE64_STANDARD.decode(value.as_str().unwrap()).unwrap();
        let expected = bytes(&output["rgb_b64"]);
        let mut actual = vec![0; expected.len()];
        rgb_from_gdi(&bytes(&input["bgra_b64"]), &mut actual);
        assert_eq!(actual, expected, "case {index}");
    }
}

/// How a picker has ended, and every outline that it has shown, in the coordinates of its window.
#[derive(Debug, PartialEq)]
struct Picking {
    /// `None` means that it is still open, `Some(None)` that it was cancelled.
    end: Option<Option<Rect>>,
    outlines: Vec<[i32; 4]>,
}

#[test]
fn picker_reacts_to_clicks_moves_and_escape() {
    for Case { index, input, output } in cases("picker_events") {
        let origin = match &input["monitor"] {
            Value::Null => Point { x: 0, y: 0 },
            monitor => point(&monitor["left"], &monitor["top"]),
        };
        let actual = pick(input["events"].as_array().unwrap(), origin);
        let still_open = output["still_open"] == true;
        let recorded = Picking {
            end: (!still_open).then(|| optional_region(&output["region"])),
            outlines: recorded_outlines(output["canvas_calls"].as_array().unwrap()),
        };
        check(index, CHANGED_SELECTIONS, &actual.end, &recorded.end);
        assert_eq!(actual.outlines, recorded.outlines, "case {index}");
    }
}

fn pick(events: &[Value], origin: Point) -> Picking {
    let mut selection = Selection::default();
    let mut picking = Picking { end: None, outlines: Vec::new() };
    // The recording lets the time after the last event pass, in which the picker closes.
    for event in events.iter().chain([&json!(["timer"])]) {
        let reaction = match event[0].as_str().unwrap() {
            "click" => selection.press(point(&event[1], &event[2])),
            "move" => selection.move_to(point(&event[1], &event[2])),
            "escape" => selection.cancel(),
            "timer" => selection.release(),
            other => panic!("unknown event {other}"),
        };
        match reaction {
            Reaction::Nothing => {}
            Reaction::Outline(first, second) => picking.outlines.push([
                first.x - origin.x,
                first.y - origin.y,
                second.x - origin.x,
                second.y - origin.y,
            ]),
            Reaction::Finish(region) => {
                assert_eq!(picking.end, None, "it has closed twice");
                picking.end = Some(region);
            }
        }
    }
    picking
}

/// Each outline consists of a white and a red line on the same path.
fn recorded_outlines(calls: &[Value]) -> Vec<[i32; 4]> {
    let is_line = |call: &&Value| call[0] == "create_rectangle" || call[0] == "coords";
    let lines: Vec<[i32; 4]> =
        calls.iter().filter(is_line).map(|call| std::array::from_fn(|side| signed(&call[2][side]))).collect();
    let (pairs, rest) = lines.as_chunks::<2>();
    assert!(rest.is_empty());
    pairs
        .iter()
        .map(|[white, red]| {
            assert_eq!(white, red);
            *white
        })
        .collect()
}
