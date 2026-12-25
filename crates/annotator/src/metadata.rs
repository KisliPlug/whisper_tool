//! `annotations.json`: notes and drawings in pixels of the untouched screenshot.

use serde::Serialize;
use tool_core::screen::SCREENSHOT_FILE;

use crate::document::{Document, Note};
use crate::geometry::{Area, Point, round_half_up};
use crate::item::{Item, Shape, triangle_corners};

/// The order of the fields is the order in the file.
#[derive(Debug, Serialize)]
pub struct Annotations {
    version: u32,
    /// The untouched picture next to this file.
    image: &'static str,
    size: Size,
    coordinate_space: &'static str,
    notes: Vec<NoteEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
struct NoteEntry {
    id: u32,
    name: String,
    text: String,
    items: Vec<ItemEntry>,
}

#[derive(Debug, Serialize)]
struct ItemEntry {
    /// Counts from 1 inside of each note.
    id: usize,
    color: String,
    color_name: &'static str,
    #[serde(flatten)]
    geometry: Geometry,
}

type Position = [i64; 2];
/// Left, top, right, bottom.
type Edges = [i64; 4];

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Geometry {
    Freehand { points: Vec<Position>, width: u32, bbox: Edges },
    Line { points: [Position; 2], width: u32, bbox: Edges },
    Arrow { points: [Position; 2], width: u32, bbox: Edges },
    Rectangle { bbox: Edges, width: u32 },
    Triangle { points: [Position; 3], bbox: Edges, width: u32 },
    Ellipse { bbox: Edges, width: u32 },
    Text { xy: Position, bbox: Edges, text: String, font_size: u32 },
}

impl Annotations {
    /// Leaves out notes without content.
    pub fn new(document: &Document, size: Size) -> Self {
        Self {
            version: 1,
            image: SCREENSHOT_FILE,
            size,
            coordinate_space: "screenshot_pixels",
            notes: document.notes_with_content().map(|note| note_entry(document, note)).collect(),
        }
    }
}

fn note_entry(document: &Document, note: &Note) -> NoteEntry {
    let items = document.items_of(note.id).zip(1..).map(|(item, id)| item_entry(item, id));
    NoteEntry { id: note.id.0, name: note.display_name(), text: note.text.clone(), items: items.collect() }
}

fn item_entry(item: &Item, id: usize) -> ItemEntry {
    let color = item.style.color;
    ItemEntry { id, color: color.hex(), color_name: color.name(), geometry: geometry(item) }
}

fn geometry(item: &Item) -> Geometry {
    let width = item.style.width;
    let bbox = edges(item.area());
    match &item.shape {
        Shape::Pen(points) => {
            Geometry::Freehand { points: points.iter().copied().map(position).collect(), width, bbox }
        }
        Shape::Line(line) => Geometry::Line { points: [line.start, line.end].map(position), width, bbox },
        Shape::Arrow(line) => Geometry::Arrow { points: [line.start, line.end].map(position), width, bbox },
        Shape::Rectangle(_) => Geometry::Rectangle { bbox, width },
        Shape::Triangle(area) => {
            Geometry::Triangle { points: triangle_corners(*area).map(position), bbox, width }
        }
        Shape::Ellipse(_) => Geometry::Ellipse { bbox, width },
        Shape::Text(text) => Geometry::Text {
            xy: position(text.area.top_left()),
            bbox,
            text: text.text.clone(),
            font_size: item.style.font_size,
        },
    }
}

fn position(point: Point) -> Position {
    [whole(point.x), whole(point.y)]
}

/// Rounds the edges, not the width and the height.
fn edges(area: Area) -> Edges {
    [area.x, area.y, area.right(), area.bottom()].map(whole)
}

fn whole(value: f64) -> i64 {
    round_half_up(value) as i64
}
