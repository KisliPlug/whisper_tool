//! Reads the recordings of the former editor.

use serde_json::Value;
use tool_annotator::color::StrokeColor;
use tool_annotator::document::Document;
use tool_annotator::draft::Draft;
use tool_annotator::geometry::{Area, Point};
use tool_annotator::item::{Item, ItemId, NoteId, Segment, Shape, Style, TextBox};
use tool_annotator::tool::Tool;
use tool_fixtures::Case;

/// Without the cases about `clear`: the former editor had a tool that drew items of this type. Now the button
/// removes the drawings at once.
pub(crate) fn cases(name: &str) -> Vec<Case> {
    let mut cases = tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name);
    cases.retain(|case| !has_clear_item(&case.input) && !has_clear_item(&case.output));
    cases
}

fn has_clear_item(value: &Value) -> bool {
    match value {
        Value::Object(fields) => {
            fields.get("type").is_some_and(|kind| kind == "clear") || fields.values().any(has_clear_item)
        }
        Value::Array(values) => values.iter().any(has_clear_item),
        _ => false,
    }
}

pub(crate) fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| panic!("not a number: {value}"))
}

pub(crate) fn whole(value: &Value) -> u32 {
    value.as_u64().and_then(|value| value.try_into().ok()).unwrap_or_else(|| panic!("not a size: {value}"))
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("not a text: {value}"))
}

pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap_or_else(|| panic!("not a list: {value}"))
}

pub(crate) fn point(value: &Value) -> Point {
    Point::new(number(&value["x"]), number(&value["y"]))
}

pub(crate) fn area(value: &Value) -> Area {
    Area::new(number(&value["x"]), number(&value["y"]), number(&value["w"]), number(&value["h"]))
}

pub(crate) fn color(name: &Value) -> StrokeColor {
    let name = text(name);
    StrokeColor::ALL
        .into_iter()
        .find(|color| color.name() == name)
        .unwrap_or_else(|| panic!("no color: {name}"))
}

/// The recording gives names to items. Only their number matters: `item7` becomes 7, any other name 0.
pub(crate) fn item_id(value: &Value) -> ItemId {
    ItemId(text(value).strip_prefix("item").and_then(|number| number.parse().ok()).unwrap_or(0))
}

pub(crate) fn style(value: &Value) -> Style {
    // Pen strokes were recorded without a size for texts.
    let font_size = value.get("fontSize").map_or(Style::default().font_size, whole);
    Style { color: color(&value["colorName"]), width: whole(&value["width"]), font_size }
}

pub(crate) fn item(value: &Value) -> Item {
    Item {
        id: item_id(&value["id"]),
        note: NoteId(whole(&value["noteId"])),
        style: style(value),
        shape: shape(value),
    }
}

pub(crate) fn items(value: &Value) -> Vec<Item> {
    list(value).iter().map(item).collect()
}

fn shape(value: &Value) -> Shape {
    let segment = || Segment { start: point(&value["start"]), end: point(&value["end"]) };
    let area = || area(&value["box"]);
    match text(&value["type"]) {
        "pen" => Shape::Pen(list(&value["points"]).iter().map(point).collect()),
        "line" => Shape::Line(segment()),
        "arrow" => Shape::Arrow(segment()),
        "rect" => Shape::Rectangle(area()),
        "triangle" => Shape::Triangle(area()),
        "ellipse" => Shape::Ellipse(area()),
        "text" => Shape::Text(TextBox { area: area(), text: text(&value["text"]).to_owned() }),
        other => panic!("no such item: {other}"),
    }
}

/// The names of the tools in the recordings, except for `clear`, which is no tool any more.
pub(crate) fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "select",
        Tool::Pen => "pen",
        Tool::Line => "line",
        Tool::Arrow => "arrow",
        Tool::Rectangle => "rect",
        Tool::Triangle => "triangle",
        Tool::Ellipse => "ellipse",
        Tool::Text => "text",
    }
}

pub(crate) fn tool(name: &str) -> Option<Tool> {
    Tool::ALL.into_iter().find(|tool| tool_name(*tool) == name)
}

/// An item that is still being drawn.
pub(crate) fn draft(value: &Value) -> Draft {
    let positions: Vec<Point> = match value.get("points") {
        Some(points) => list(points).iter().map(point).collect(),
        None => vec![point(&value["start"]), point(&value["end"])],
    };
    let tool = tool(text(&value["type"])).expect("a tool draws it");
    let mut draft = Draft::begin(tool, style(value), positions[0]);
    for position in &positions[1..] {
        draft.extend_to(*position);
    }
    draft
}

/// `{notes, activeNoteId, items}`, as the history of the former editor kept it.
pub(crate) fn document(value: &Value) -> Document {
    let mut document = Document::default();
    for note in list(&value["notes"]) {
        let id = NoteId(whole(&note["id"]));
        while document.notes().iter().all(|existing| existing.id != id) {
            document.add_note();
        }
        document.activate(id);
        let place = document.active_note_mut();
        place.name = note.get("name").map(|name| text(name).to_owned());
        text(&note["text"]).clone_into(&mut place.text);
    }
    document.activate(NoteId(whole(&value["activeNoteId"])));
    document.items = items(&value["items"]);
    document
}
