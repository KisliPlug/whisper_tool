//! The item that the pointer is drawing at the moment.

use crate::geometry::{Area, Point};
use crate::item::{Item, ItemId, NoteId, Segment, Shape, Style, TextBox};
use crate::tool::Tool;

const SHORTEST_LINE: f64 = 4.0;
const SHORTEST_SIDE: f64 = 8.0;
/// A text box drawn smaller than this gets the usual size: a click is enough for a text.
const SMALLEST_TEXT_BOX: f64 = 20.0;
const USUAL_TEXT_BOX: (f64, f64) = (280.0, 120.0);

/// Keeps the tool and the style with which it was begun.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    tool: Tool,
    style: Style,
    /// All positions for the pen, first and last position for the other tools.
    points: Vec<Point>,
}

impl Draft {
    pub fn begin(tool: Tool, style: Style, position: Point) -> Self {
        Self { tool, style, points: vec![position] }
    }

    pub fn is_pen(&self) -> bool {
        self.tool == Tool::Pen
    }

    pub fn extend_to(&mut self, position: Point) {
        if !self.is_pen() {
            self.points.truncate(1);
        }
        self.points.push(position);
    }

    /// The finished item, or `None` when it is too small to be meant.
    pub fn finish(&self, id: ItemId, note: NoteId) -> Option<Item> {
        let drawn = Segment { start: self.start(), end: self.end() };
        let area = self.area();
        let large_enough = match self.tool {
            Tool::Pen => self.points.len() >= 2,
            Tool::Line | Tool::Arrow => drawn.length() >= SHORTEST_LINE,
            Tool::Text => true,
            _ => area.width >= SHORTEST_SIDE && area.height >= SHORTEST_SIDE,
        };
        let shape = if self.tool == Tool::Text { self.text_box() } else { self.shape()? };
        large_enough.then_some(Item { id, note, style: self.style, shape })
    }

    /// What the picture shows until the button is released; `None` before the first movement of the pen.
    pub fn preview(&self, id: ItemId, note: NoteId) -> Option<Item> {
        Some(Item { id, note, style: self.style, shape: self.shape()? })
    }

    fn start(&self) -> Point {
        self.points[0]
    }

    fn end(&self) -> Point {
        self.points[self.points.len() - 1]
    }

    fn area(&self) -> Area {
        Area::between(self.start(), self.end())
    }

    fn shape(&self) -> Option<Shape> {
        let segment = Segment { start: self.start(), end: self.end() };
        match self.tool {
            Tool::Select => None,
            Tool::Pen => (self.points.len() >= 2).then(|| Shape::Pen(self.points.as_slice().into())),
            Tool::Line => Some(Shape::Line(segment)),
            Tool::Arrow => Some(Shape::Arrow(segment)),
            Tool::Rectangle => Some(Shape::Rectangle(self.area())),
            Tool::Triangle => Some(Shape::Triangle(self.area())),
            Tool::Ellipse => Some(Shape::Ellipse(self.area())),
            Tool::Text => Some(Shape::Text(TextBox { area: self.area(), text: String::new() })),
        }
    }

    fn text_box(&self) -> Shape {
        let drawn = self.area();
        let too_small = drawn.width < SMALLEST_TEXT_BOX || drawn.height < SMALLEST_TEXT_BOX;
        let usual = Area::new(self.start().x, self.start().y, USUAL_TEXT_BOX.0, USUAL_TEXT_BOX.1);
        Shape::Text(TextBox { area: if too_small { usual } else { drawn }, text: String::new() })
    }
}
