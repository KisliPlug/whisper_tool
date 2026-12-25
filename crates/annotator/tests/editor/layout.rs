//! The places of all parts of the window. Those of the wheel are the ones of the former editor.

use serde_json::Value;
use tool_annotator::color::StrokeColor;
use tool_annotator::geometry::{Area, Offset, Point};
use tool_annotator::wheel::{RingButton, Section, Wheel};
use tool_annotator::window::layout::{PanelLayout, StageLayout, WheelLayout, WheelPart, WindowLayout};

use crate::recorded::{area, cases, list, number};

/// Pages put things on multiples of 1/64, and the measured places were written with two decimals.
const PRECISION: f64 = 0.03;

const SMALLEST_WINDOW: (f64, f64) = (964.0, 641.0);
const WINDOWS: [(f64, f64); 3] = [SMALLEST_WINDOW, (1084.0, 721.0), (2560.0, 1400.0)];

#[test]
fn the_parts_fill_the_window() {
    for window in WINDOWS {
        let layout = layout(window, 1);
        let parts = [layout.tools.whole, layout.stage, layout.status_bar.whole, layout.panel.whole];
        assert_apart(&parts);
        let covered: f64 = parts.iter().map(|part| part.width * part.height).sum();
        assert_eq!(covered, window.0 * window.1, "{window:?}");
        assert_eq!(Area::enclosing(parts.into_iter()), Some(layout.whole));
    }
}

#[test]
fn the_buttons_on_the_left_and_below_the_picture_have_room() {
    for window in WINDOWS {
        let WindowLayout { tools, status_bar, .. } = layout(window, 1);
        let mut buttons: Vec<_> =
            (0..RingButton::all().count()).map(|index| tools.ring_button(index)).collect();
        buttons.extend([tools.divider(), tools.wheel()]);
        assert_room(tools.whole, &buttons);
        let undo = [status_bar.undo(), status_bar.redo(), status_bar.picture_size()];
        let zoom = [status_bar.zoom_out(), status_bar.zoom(), status_bar.zoom_in(), status_bar.fit()];
        assert_room(status_bar.whole, &[undo.as_slice(), &zoom].concat());
    }
}

#[test]
fn the_panel_has_room_for_everything() {
    for window in WINDOWS {
        for notes in [1, 2, 4, 5, 50] {
            let panel = layout(window, notes).panel;
            let saving = [panel.save, panel.save_to_clipboard, panel.save_pictures, panel.cancel];
            let others = [panel.title, panel.notes, panel.note_text, panel.colors, panel.settings.whole];
            assert_room(panel.whole, &[others.as_slice(), &panel.dividers, &saving].concat());
        }
    }
}

#[test]
fn the_list_of_notes_grows_with_them() {
    let list_height = |notes| layout((1084.0, 721.0), notes).panel.notes.height;
    assert_eq!(list_height(1), PanelLayout::NOTE_HEIGHT);
    assert_eq!(list_height(3), PanelLayout::NOTE_HEIGHT + 2.0 * PanelLayout::NOTE_STEP);
    // The text of a note keeps some room.
    assert_eq!(list_height(50), list_height(80));
}

#[test]
fn a_small_picture_stands_in_the_middle() {
    let stage = StageLayout::new((756.0, 685.0), (400.0, 300.0));
    assert_eq!((stage.has_more, stage.largest_scroll()), ((false, false), (0.0, 0.0)));
    assert_eq!(stage.picture(), Area::new(178.0, 192.5, 400.0, 300.0));
}

#[test]
fn a_large_picture_has_a_margin_and_scroll_bars() {
    let stage = StageLayout::new((756.0, 685.0), (1200.0, 900.0));
    assert_eq!((stage.has_more, stage.visible), ((true, true), (744.0, 673.0)));
    assert_eq!(stage.picture().top_left(), Point::new(18.0, 18.0));
    assert_eq!(stage.largest_scroll(), (1236.0 - 744.0, 936.0 - 673.0));
}

#[test]
fn a_scroll_bar_can_make_the_other_one_necessary() {
    // With its margins the picture is as wide as the stage, but there is a bar on the right.
    let stage = StageLayout::new((756.0, 685.0), (720.0, 900.0));
    assert_eq!((stage.has_more, stage.visible), ((true, true), (744.0, 673.0)));
    let narrower = StageLayout::new((756.0, 685.0), (708.0, 900.0));
    assert_eq!((narrower.has_more, narrower.visible), ((false, true), (744.0, 685.0)));
}

#[test]
fn a_fitted_picture_needs_no_scroll_bar() {
    let stage = (756.0, 685.0);
    let stage = StageLayout::new(stage, StageLayout::room_for_picture(stage));
    assert_eq!(stage.has_more, (false, false));
}

#[test]
fn the_wheel_has_its_places() {
    for case in cases("ui_layout").iter().filter(|case| !case.input["wheel"].is_null()) {
        let recorded = &case.output;
        let window = &case.input["viewport"];
        let window = Area::new(0.0, 0.0, number(&window["width"]), number(&window["height"]));
        let wheel = WheelLayout { anchor: area(&recorded["wheel_dot"]).center(), window };
        assert_place(wheel.whole(), &recorded["wheel_host"]);
        assert_place(around(wheel.anchor, WheelLayout::DOT_RADIUS), &recorded["wheel_dot"]);
        assert_place(around(wheel.anchor, WheelLayout::MENU_RADIUS), &recorded["wheel_center"]);
        assert_section(wheel, Section::Tools, &recorded["segment_draw"]);
        assert_section(wheel, Section::Colors, &recorded["segment_color"]);
        assert_section(wheel, Section::Settings, &recorded["segment_settings"]);

        let buttons = list(&recorded["ring_items"]);
        assert_eq!(buttons.len(), WheelLayout::BUTTONS);
        for (index, button) in buttons.iter().enumerate() {
            // The one under the pointer is larger, around the same middle.
            let radius = number(&button["w"]) / 2.0;
            assert_place(around(wheel.button(index), radius), button);
        }
    }
}

#[test]
fn both_rings_have_a_place_for_every_button() {
    assert_eq!(RingButton::all().count(), WheelLayout::BUTTONS);
    assert_eq!(StrokeColor::ALL.len(), WheelLayout::BUTTONS);
}

#[test]
fn an_open_wheel_does_not_cover_the_parts_around_the_picture() {
    for window in WINDOWS {
        let layout = layout(window, 1);
        let mut wheel = Wheel::default();
        for corner in [layout.whole.top_left(), Point::new(layout.whole.right(), layout.whole.bottom())] {
            let disc = around(layout.wheel(&wheel).anchor, WheelLayout::DISC_RADIUS);
            assert_room(layout.stage, &[disc]);
            wheel.drag_to(corner, layout.stage);
        }
    }
}

#[test]
fn a_closed_wheel_is_only_its_dot() {
    let wheel = wheel_at(200.0, 300.0);
    let part = |x: f64, y: f64| wheel.part_at(wheel.anchor.moved_by(Offset { x, y }), None);
    assert_eq!(part(0.0, 0.0), Some(WheelPart::Dot));
    assert_eq!(part(0.0, WheelLayout::CLOSED_DOT_RADIUS), Some(WheelPart::Dot));
    assert_eq!(part(0.0, WheelLayout::CLOSED_DOT_RADIUS + 1.0), None);
}

#[test]
fn an_open_wheel_consists_of_dot_sections_buttons_and_gaps() {
    let wheel = wheel_at(200.0, 300.0);
    let part = |x: f64, y: f64| wheel.part_at(wheel.anchor.moved_by(Offset { x, y }), Some(Section::Tools));
    assert_eq!(part(0.0, -20.0), Some(WheelPart::Dot));
    assert_eq!(part(0.0, -35.0), Some(WheelPart::Section(Section::Tools)));
    assert_eq!(part(-30.0, 20.0), Some(WheelPart::Section(Section::Colors)));
    assert_eq!(part(30.0, 20.0), Some(WheelPart::Section(Section::Settings)));
    // The first button is at the top, and the ring goes on clockwise.
    assert_eq!(part(0.0, -82.0), Some(WheelPart::Button(0)));
    assert_eq!(part(80.0, -14.0), Some(WheelPart::Button(2)));
    assert_eq!(part(110.0, 110.0), Some(WheelPart::Gap));
    assert_eq!(part(130.0, 0.0), None);
}

#[test]
fn the_settings_belong_to_the_wheel_while_it_shows_them() {
    let wheel = wheel_at(200.0, 300.0);
    let inside = wheel.settings().whole.center();
    assert_eq!(wheel.part_at(inside, Some(Section::Settings)), Some(WheelPart::Settings));
    assert_eq!(wheel.part_at(inside, Some(Section::Tools)), None);
}

#[test]
fn the_settings_of_the_wheel_stay_in_the_window() {
    for (x, y) in [(172.0, 116.0), (172.0, 489.0), (500.0, 300.0), (576.0, 489.0)] {
        let wheel = wheel_at(x, y);
        let settings = wheel.settings();
        assert_room(wheel.window, &[settings.whole]);
        assert_room(settings.whole, &[settings.settings().whole, settings.clear()]);
        assert_apart(&[around(wheel.anchor, WheelLayout::DISC_RADIUS), settings.whole]);
    }
}

fn layout((width, height): (f64, f64), notes: usize) -> WindowLayout {
    WindowLayout::new(Area::new(0.0, 0.0, width, height), notes)
}

/// In the smallest window.
fn wheel_at(x: f64, y: f64) -> WheelLayout {
    let (width, height) = SMALLEST_WINDOW;
    WheelLayout { anchor: Point::new(x, y), window: Area::new(0.0, 0.0, width, height) }
}

/// Tries a place between the dot and the ring, in the direction of the recorded section.
fn assert_section(wheel: WheelLayout, section: Section, recorded: &Value) {
    let middle = area(recorded).center();
    let share = 36.0 / middle.distance_to(wheel.anchor);
    let direction = middle.offset_from(wheel.anchor);
    let place = wheel.anchor.moved_by(Offset { x: direction.x * share, y: direction.y * share });
    let part = wheel.part_at(place, Some(Section::Tools));
    assert_eq!(part, Some(WheelPart::Section(section)));
}

fn around(center: Point, radius: f64) -> Area {
    Area::new(center.x - radius, center.y - radius, 2.0 * radius, 2.0 * radius)
}

fn assert_place(actual: Area, recorded: &Value) {
    let expected = area(recorded);
    let differences = [
        actual.x - expected.x,
        actual.y - expected.y,
        actual.width - expected.width,
        actual.height - expected.height,
    ];
    assert!(differences.iter().all(|difference| difference.abs() < PRECISION), "{actual:?} != {expected:?}");
}

/// All parts are inside, and none covers another one.
fn assert_room(whole: Area, parts: &[Area]) {
    for part in parts {
        let corner = Point::new(part.right(), part.bottom());
        assert!(whole.contains(part.top_left(), 0.0) && whole.contains(corner, 0.0), "{part:?} in {whole:?}");
    }
    assert_apart(parts);
}

/// Common edges are allowed.
fn assert_apart(parts: &[Area]) {
    const TOLERANCE: f64 = 1e-6;
    for (index, first) in parts.iter().enumerate() {
        for second in &parts[index + 1..] {
            assert!(!first.grown(-TOLERANCE).touches(*second), "{first:?} covers {second:?}");
        }
    }
}
