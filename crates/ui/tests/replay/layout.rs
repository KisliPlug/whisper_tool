//! Measures, line breaks, texts, fonts, colors and lifetimes of the windows.

use std::time::Duration;

use serde_json::Value;
use tool_fixtures::Case;
use tool_ui::color::Color;
use tool_ui::overlay::appearance::FontRole;
use tool_ui::overlay::fonts::Fonts;
use tool_ui::overlay::layout::{Label, Size, TextMeasure};
use tool_ui::overlay::line_breaking::wrap;
use tool_ui::overlay::{indicator, popup};

use crate::replay::support::{layout_of, list, load, number, replay, size, text, whole_number};

/// Left, top, width and height.
fn area(value: &Value) -> [i32; 4] {
    ["x", "y", "width", "height"].map(|key| whole_number(&value[key]))
}

#[test]
fn windows_and_their_parts_have_the_recorded_measures() {
    /// Of the computer that the cases come from.
    const SCREEN: Size = Size { width: 2560, height: 1600 };
    for Case { index, input, output } in load("tk_layout") {
        let layout = layout_of(&input, &Fonts::new(whole_number(&input["dpi"])).unwrap());
        let position = if layout.meter.is_some() { indicator::position } else { popup::position };
        let (left, top) = position(SCREEN, layout.size);
        let window = [left, top, layout.size.width, layout.size.height];
        assert_eq!(window, area(&output["placed"]), "case {index}");

        let labels = layout.labels.iter().map(|label| [label.left, label.top, label.width, label.height]);
        let meter = layout.meter.map(|meter| [meter.left, meter.top, meter.size.width, meter.size.height]);
        let parts: Vec<_> = labels.chain(meter).collect();
        let recorded = list(&output["children"]).iter().filter(|child| child["class"] != "Frame");
        assert_eq!(parts, recorded.map(area).collect::<Vec<_>>(), "case {index}");
    }
}

#[test]
fn windows_keep_the_recorded_distance_to_the_edges() {
    for Case { index, input, output } in load("window_position") {
        let position = match text(&input["window"]) {
            "popup" => popup::position,
            "indicator" => indicator::position,
            other => panic!("unknown window {other}"),
        };
        let place = position(size(&input["screen"]), size(&input["requested"]));
        assert_eq!(place, (whole_number(&output["x"]), whole_number(&output["y"])), "case {index}");
    }
}

#[test]
fn lines_break_at_the_recorded_places() {
    for Case { index, input, output } in load("tk_wrapping") {
        let fonts = Fonts::new(whole_number(&input["dpi"])).unwrap();
        let role = match text(&input["font"]) {
            "popup_text" => FontRole::PopupText,
            "popup_subject" => FontRole::PopupSubject,
            "indicator_device" => FontRole::IndicatorDevice,
            other => panic!("unknown font {other}"),
        };
        let limit = whole_number(&input["wraplength"]);
        let lines = wrap(text(&input["text"]), Some(limit), &|text| fonts.width(role, text));
        // A line feed counts as the end of its line there.
        let recorded = list(&output["lines"]).iter().map(|line| text(line).trim_end_matches('\n'));
        assert_eq!(lines, recorded.collect::<Vec<_>>(), "case {index}");
    }
}

#[test]
fn popups_stay_for_the_recorded_time() {
    // The usual time used to be a setting, which nobody has ever changed.
    let cases = load("popup_ttl").into_iter().filter(|case| case.input["default_ms"] == 4200);
    for Case { index, input, output } in cases {
        // There are no negative times any more.
        let requested = input["ttl_ms"].as_f64().map(|time| Duration::from_secs_f64(time.max(0.0) / 1000.0));
        let lifetime = popup::lifetime(requested).as_millis() as f64;
        assert_eq!(lifetime, number(&output["close_after_ms"]), "case {index}");
    }
}

/// Text, font family, points, weight and color.
type Look = (String, String, i32, i32, Color);

fn look(label: &Label) -> Look {
    let text = label.lines.iter().map(|line| line.text.as_str()).collect();
    let font = label.role.spec();
    (text, font.face.to_owned(), font.points, font.weight, label.color)
}

fn recorded_look(label: &Value) -> Look {
    let options = &label["options"];
    let font = &options["font"];
    let weight = if font[2] == "bold" { 700 } else { 400 };
    // Lines do not contain the line feeds between them.
    let text_without_breaks = text(&options["text"]).replace('\n', "");
    let family = text(&font[0]).to_owned();
    (text_without_breaks, family, whole_number(&font[1]), weight, recorded_color(&options["fg"]))
}

/// `#rrggbb`
fn recorded_color(value: &Value) -> Color {
    Color(u32::from_str_radix(text(value).strip_prefix('#').unwrap(), 16).unwrap())
}

const CHANGED_INDICATORS: &[(usize, &str)] = &[(4, "there are only two modes, so nothing else can be shown")];

#[test]
fn labels_have_the_recorded_texts_fonts_and_colors() {
    let fonts = Fonts::new(96).unwrap();
    replay("popup_model", &[], |case| check_look(&case, &fonts));
    replay("indicator_model", CHANGED_INDICATORS, |case| check_look(&case, &fonts));
}

fn check_look(case: &Case, fonts: &Fonts) {
    let Case { index, input, output } = case;
    let layout = layout_of(input, fonts);
    let window = &output["window"];
    let frame = &window["children"][0];
    let inside = &frame["children"][0];
    assert_eq!(layout.palette.border, recorded_color(&window["options"]["bg"]), "case {index}");
    assert_eq!(layout.palette.background, recorded_color(&inside["options"]["bg"]), "case {index}");
    assert_eq!(layout.frame_width, whole_number(&frame["options"]["padx"]), "case {index}");

    let labels: Vec<_> = layout.labels.iter().map(look).collect();
    let recorded = list(&inside["children"]).iter().filter(|child| child["class"] == "Label");
    assert_eq!(labels, recorded.map(recorded_look).collect::<Vec<_>>(), "case {index}");
}
