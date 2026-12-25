//! Positions, picking and resizing: the same numbers as in the former editor.

use tool_annotator::editor::Grid;
use tool_annotator::geometry::{Area, Offset, Point, round_half_up};
use tool_annotator::item::{
    Corner, Item, ItemId, NoteId, Reach, Segment, Shape, Style, TextBox, triangle_corners,
};
use tool_fixtures::Case;

use crate::recorded::{area, cases, item, items, list, number, point, text, whole};

#[test]
fn halves_are_rounded_up() {
    for case in cases("js_math_round") {
        assert_eq!(round_half_up(number(&case.input)), number(&case.output), "case {}", case.index);
    }
}

#[test]
fn areas_never_have_a_negative_size() {
    for case in cases("normalize_box") {
        assert_eq!(area(&case.input).normalized(), area(&case.output), "case {}", case.index);
    }
    for case in cases("box_from_points") {
        let between = Area::between(point(&case.input[0]), point(&case.input[1]));
        assert_eq!(between, area(&case.output), "case {}", case.index);
    }
}

#[test]
fn every_item_has_an_area() {
    for case in cases("item_box").iter().filter(|case| !case.output.is_null()) {
        assert_eq!(item(&case.input).area(), area(&case.output), "case {}", case.index);
    }
}

#[test]
fn the_selection_frame_encloses_all_items() {
    for case in cases("combined_box") {
        let expected = (!case.output.is_null()).then(|| area(&case.output));
        let areas = items(&case.input);
        assert_eq!(Area::enclosing(areas.iter().map(Item::area)), expected, "case {}", case.index);
    }
}

#[test]
fn edges_belong_to_an_area() {
    /// Some cases have a margin of their own.
    const USUAL_MARGIN: f64 = 5.0;
    for case in cases("point_in_box") {
        let margin = case.input.get("pad").map_or(USUAL_MARGIN, number);
        let inside = area(&case.input["box"]).contains(point(&case.input["point"]), margin);
        assert_eq!(inside, case.output, "case {}", case.index);
    }
    // An item without an area does not exist any more.
    let has_areas = |case: &&Case| list(&case.input).iter().all(|area| !area.is_null());
    for case in cases("boxes_intersect").iter().filter(has_areas) {
        let touching = area(&case.input[0]).touches(area(&case.input[1]));
        assert_eq!(touching, case.output, "case {}", case.index);
    }
}

#[test]
fn distances_are_measured_to_the_nearest_point_of_a_line() {
    for case in cases("distance_to_segment") {
        let distance =
            point(&case.input[0]).distance_to_segment(point(&case.input[1]), point(&case.input[2]));
        assert!((distance - number(&case.output)).abs() < 1e-9, "case {}: {distance}", case.index);
    }
}

#[test]
fn a_press_picks_what_is_near_enough() {
    for case in cases("hit_test") {
        let is_hit = item(&case.input[0]).is_hit(point(&case.input[1]), Reach::default());
        assert_eq!(is_hit, case.output, "case {}", case.index);
    }
}

#[test]
fn corners_can_be_grabbed() {
    for case in cases("handle_at") {
        let found = item(&case.input[0]).corner_at(point(&case.input[1]), Reach::default());
        assert_eq!(found, case.output.as_str().map(corner), "case {}", case.index);
    }
}

#[test]
fn only_a_reduced_picture_needs_more_reach() {
    assert_eq!(Reach::at_scale(1.0), Reach::default());
    assert_eq!(Reach::at_scale(2.0), Reach::default());
    let (item, beside) = (rectangle(Area::new(100.0, 100.0, 50.0, 50.0)), Point::new(130.0, 170.0));
    assert!(!item.is_hit(beside, Reach::default()));
    assert!(item.is_hit(beside, Reach::at_scale(0.2)));
}

#[test]
fn a_shape_covers_only_what_is_below_its_line() {
    let area = Area::new(100.0, 100.0, 200.0, 100.0);
    let line = Segment { start: Point::new(100.0, 100.0), end: Point::new(300.0, 100.0) };
    let (above, below) = (-1.0, 1.0);
    // Each with a place on its line, and with the direction that leads away from it.
    let shapes = [
        (Shape::Pen([line.start, line.end].into()), Point::new(200.0, 100.0), above),
        (Shape::Line(line), Point::new(200.0, 100.0), above),
        (Shape::Arrow(line), Point::new(200.0, 100.0), above),
        (Shape::Rectangle(area), Point::new(200.0, 100.0), above),
        (Shape::Triangle(area), Point::new(200.0, 200.0), below),
        (Shape::Ellipse(area), Point::new(200.0, 100.0), above),
    ];
    for (shape, place, direction) in shapes {
        let item = item_with(shape);
        let is_covered =
            |distance: f64| item.has_stroke_at(place.moved_by(Offset { x: 0.0, y: direction * distance }));
        // Half of the usual width.
        assert!(is_covered(0.0) && is_covered(1.9) && !is_covered(2.1), "{item:?}");
        assert!(!item.has_corners() || !item.has_stroke_at(area.center()), "{item:?}");
    }
    let text = item_with(Shape::Text(TextBox { area, text: "door".to_owned() }));
    assert!(!text.has_stroke_at(area.top_left()) && !text.has_stroke_at(area.center()));
}

#[test]
fn dragging_a_corner_resizes_the_item() {
    for case in cases("resize_item") {
        let original = rectangle(area(&case.input["box"]));
        let resized = original.resized(corner(text(&case.input["handle"])), point(&case.input["point"]));
        assert_eq!(resized, rectangle(area(&case.output)), "case {}", case.index);
    }
}

#[test]
fn moving_an_item_moves_all_of_its_points() {
    for case in cases("offset_item") {
        let offset = Offset { x: number(&case.input["dx"]), y: number(&case.input["dy"]) };
        assert_eq!(item(&case.input["item"]).moved_by(offset), item(&case.output), "case {}", case.index);
    }
}

#[test]
fn positions_snap_to_the_nearest_grid_line() {
    for case in cases("snap_point") {
        let grid = Grid { size: whole(&case.input["gridSize"]), snapping: true };
        assert_eq!(grid.snap(point(&case.input)), point(&case.output), "case {}", case.index);
    }
}

#[test]
fn a_triangle_stands_on_the_lower_edge_of_its_area() {
    for case in cases("triangle_points") {
        let expected: Vec<_> = list(&case.output).iter().map(point).collect();
        assert_eq!(triangle_corners(area(&case.input)).as_slice(), expected, "case {}", case.index);
    }
}

fn rectangle(area: Area) -> Item {
    item_with(Shape::Rectangle(area))
}

fn item_with(shape: Shape) -> Item {
    Item { id: ItemId(1), note: NoteId(1), style: Style::default(), shape }
}

fn corner(name: &str) -> Corner {
    match name {
        "nw" => Corner::TopLeft,
        "ne" => Corner::TopRight,
        "sw" => Corner::BottomLeft,
        "se" => Corner::BottomRight,
        other => panic!("no such corner: {other}"),
    }
}
