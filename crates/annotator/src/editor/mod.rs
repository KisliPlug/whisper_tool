//! The drawing and what the user does with it: tools, selection, notes, settings.
//!
//! Nothing here knows a window toolkit. The window passes positions in picture pixels.

mod actions;
mod notes;
mod pointer;
mod settings;

use crate::document::Document;
use crate::geometry::{Area, Point, round_half_up};
use crate::history::History;
use crate::item::{Item, ItemId, Reach, Style};
use crate::tool::Tool;

use pointer::Gesture;

pub use pointer::Picking;
pub use settings::{FONT_SIZES, GRID_SIZES, STROKE_WIDTHS, Scale, Setting};

#[derive(Default)]
pub struct Editor {
    document: Document,
    history: History,
    tool: Tool,
    /// For the next item.
    style: Style,
    grid: Grid,
    /// Items of the active note, in the order in which they were picked.
    selection: Vec<ItemId>,
    copied: Vec<Item>,
    gesture: Gesture,
    reach: Reach,
    /// The document before a slider was grabbed: the whole drag is one undo step.
    before_adjustment: Option<Document>,
    focus: Focus,
    last_item: u64,
}

/// Where typed characters go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// No text field: letters pick tools.
    #[default]
    Picture,
    NoteText,
    NoteName,
    Text(ItemId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub size: u32,
    /// Also shows the lines.
    pub snapping: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self { size: 20, snapping: true }
    }
}

impl Grid {
    pub fn snap(self, position: Point) -> Point {
        if !self.snapping {
            return position;
        }
        let size = f64::from(self.size);
        let nearest = |value: f64| round_half_up(value / size) * size;
        Point::new(nearest(position.x), nearest(position.y))
    }

    /// Where its lines cross a side of this length. The ends of the side get none.
    pub fn lines(self, length: f64) -> impl Iterator<Item = f64> {
        let size = f64::from(self.size);
        (1..(length / size).ceil() as u32).map(move |index| f64::from(index) * size)
    }
}

impl Editor {
    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Does not change an item that is being drawn.
    pub fn choose_tool(&mut self, tool: Tool) {
        self.tool = tool;
    }

    pub fn style(&self) -> Style {
        self.style
    }

    pub fn set_reach(&mut self, reach: Reach) {
        self.reach = reach;
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn selection(&self) -> &[ItemId] {
        &self.selection
    }

    /// In the order of drawing.
    pub fn selected_items(&self) -> impl Iterator<Item = &Item> {
        self.document.items.iter().filter(|item| self.selection.contains(&item.id))
    }

    pub fn copied_items(&self) -> &[Item] {
        &self.copied
    }

    /// The item that is being drawn, as it would look now.
    pub fn draft(&self) -> Option<Item> {
        match &self.gesture {
            Gesture::Draw(draft) => draft.preview(self.next_item(), self.document.active_note().id),
            _ => None,
        }
    }

    /// The rubber band that is being drawn.
    pub fn marquee(&self) -> Option<Area> {
        match &self.gesture {
            Gesture::Marquee { start, end } => Some(Area::between(*start, *end)),
            _ => None,
        }
    }

    /// The only selected item; `None` when there are several.
    fn single_selected(&self) -> Option<&Item> {
        let mut selected = self.selected_items();
        selected.next().filter(|_| selected.next().is_none())
    }

    fn next_item(&self) -> ItemId {
        ItemId(self.last_item + 1)
    }

    /// Changes the document as one undo step.
    fn change(&mut self, edit: impl FnOnce(&mut Document)) {
        let before = self.document.clone();
        edit(&mut self.document);
        self.record_if_changed(before);
    }

    fn record_if_changed(&mut self, before: Document) {
        if before != self.document {
            self.history.record(before);
        }
    }
}
