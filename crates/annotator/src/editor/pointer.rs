//! What a drag with the left button does: draw, move, resize, select.

use std::mem;

use crate::document::Document;
use crate::draft::Draft;
use crate::geometry::{Area, Offset, Point};
use crate::item::{Corner, Item, ItemId};
use crate::tool::Tool;

use super::{Editor, Focus};

/// How far outside of the frame around the selection a press still moves it.
const SELECTION_REACH: f64 = 8.0;

/// What a press does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picking {
    /// The item under the pointer becomes the selection.
    Replace,
    /// With Shift: the item is added, or taken out again.
    Toggle,
}

#[derive(Debug, Default)]
pub(super) enum Gesture {
    #[default]
    None,
    Draw(Draft),
    Move(Movement),
    Resize(Resizing),
    Marquee {
        start: Point,
        end: Point,
    },
}

#[derive(Debug)]
pub(super) struct Movement {
    originals: Vec<Item>,
    start: Point,
    before: Document,
}

#[derive(Debug)]
pub(super) struct Resizing {
    original: Item,
    corner: Corner,
    /// From the pointer to the corner, which a press does not hit exactly. The grid makes up for it.
    grip: Offset,
    before: Document,
}

impl Editor {
    /// The button goes down on the picture. Text boxes handle a press themselves.
    pub fn press(&mut self, position: Point, picking: Picking) {
        self.leave_field();
        self.gesture = if self.tool == Tool::Select {
            self.pick(position, picking)
        } else {
            self.selection.clear();
            let start = if self.tool == Tool::Pen { position } else { self.grid.snap(position) };
            Gesture::Draw(Draft::begin(self.tool, self.style, start))
        };
    }

    pub fn drag_to(&mut self, position: Point) {
        let snapped = self.grid.snap(position);
        match &mut self.gesture {
            Gesture::None => {}
            Gesture::Draw(draft) if draft.is_pen() => draft.extend_to(position),
            Gesture::Draw(draft) => draft.extend_to(snapped),
            Gesture::Move(movement) => movement.apply(&mut self.document, snapped),
            Gesture::Resize(resizing) => resizing.apply(&mut self.document, snapped),
            Gesture::Marquee { end, .. } => *end = position,
        }
    }

    /// The button goes up, or the window has lost the pointer.
    pub fn release(&mut self) {
        match mem::take(&mut self.gesture) {
            Gesture::None => {}
            Gesture::Draw(draft) => self.finish(&draft),
            Gesture::Move(Movement { before, .. }) | Gesture::Resize(Resizing { before, .. }) => {
                self.record_if_changed(before);
            }
            Gesture::Marquee { start, end } => self.select_touched(Area::between(start, end)),
        }
    }

    /// `Escape`: forgets a running draft and the selection. A running move goes on.
    pub fn drop_draft_and_selection(&mut self) {
        if matches!(self.gesture, Gesture::Draw(_)) {
            self.gesture = Gesture::None;
        }
        self.selection.clear();
    }

    /// Whether a press here would take hold of something. Items can reach beyond the edge of the picture.
    pub fn can_pick(&self, position: Point) -> bool {
        self.tool == Tool::Select
            && (self.corner_at(position).is_some()
                || self.is_in_selection_frame(position)
                || self.item_at(position).is_some())
    }

    /// Whether something that was drawn later than this text lies above it here.
    pub fn is_text_covered(&self, text: ItemId, position: Point) -> bool {
        let later = self.document.active_items().skip_while(|item| item.id != text).skip(1);
        later.into_iter().any(|item| item.has_stroke_at(position))
    }

    /// Looks for the item with the exact position. Only geometry follows the grid.
    fn pick(&mut self, position: Point, picking: Picking) -> Gesture {
        if let Some(resizing) = self.resizing_from(position) {
            return Gesture::Resize(resizing);
        }
        if picking == Picking::Toggle || !self.is_in_selection_frame(position) {
            let Some(hit) = self.item_at(position) else {
                if picking == Picking::Replace {
                    self.selection.clear();
                }
                return Gesture::Marquee { start: position, end: position };
            };
            self.select(hit, picking);
        }
        Gesture::Move(Movement {
            originals: self.selected_items().cloned().collect(),
            start: self.grid.snap(position),
            before: self.document.clone(),
        })
    }

    /// The topmost one.
    fn item_at(&self, position: Point) -> Option<ItemId> {
        let hit = self.document.active_items().rev().find(|item| item.is_hit(position, self.reach));
        hit.map(|item| item.id)
    }

    /// Of the selected item, if it is the only one.
    fn corner_at(&self, position: Point) -> Option<(&Item, Corner)> {
        let item = self.single_selected()?;
        Some((item, item.corner_at(position, self.reach)?))
    }

    fn resizing_from(&self, position: Point) -> Option<Resizing> {
        let (item, corner) = self.corner_at(position)?;
        let distance = corner.of(item.area()).offset_from(position);
        let grip = if self.grid.snapping { Offset::default() } else { distance };
        Some(Resizing { original: item.clone(), corner, grip, before: self.document.clone() })
    }

    fn is_in_selection_frame(&self, position: Point) -> bool {
        let frame = Area::enclosing(self.selected_items().map(Item::area));
        frame.is_some_and(|frame| frame.contains(position, self.reach.of(SELECTION_REACH)))
    }

    fn select(&mut self, item: ItemId, picking: Picking) {
        let selected = self.selection.contains(&item);
        match picking {
            Picking::Toggle if selected => self.selection.retain(|id| *id != item),
            Picking::Toggle => self.selection.push(item),
            Picking::Replace if selected => {}
            Picking::Replace => self.selection = vec![item],
        }
    }

    fn select_touched(&mut self, area: Area) {
        let touched = self.document.active_items().filter(|item| item.area().touches(area));
        self.selection = touched.map(|item| item.id).collect();
    }

    fn finish(&mut self, draft: &Draft) {
        let Some(item) = draft.finish(self.next_item(), self.document.active_note().id) else { return };
        let (id, is_text) = (item.id, item.is_text());
        self.last_item = id.0;
        self.change(|document| document.items.push(item));
        self.selection = vec![id];
        if is_text {
            self.tool = Tool::Select;
            self.focus = Focus::Text(id);
        }
    }
}

impl Movement {
    fn apply(&self, document: &mut Document, position: Point) {
        let offset = position.offset_from(self.start);
        for original in &self.originals {
            put_back(document, original.moved_by(offset));
        }
    }
}

impl Resizing {
    fn apply(&self, document: &mut Document, position: Point) {
        put_back(document, self.original.resized(self.corner, position.moved_by(self.grip)));
    }
}

/// Does nothing when the item was deleted during the drag.
fn put_back(document: &mut Document, item: Item) {
    if let Some(place) = document.items.iter_mut().find(|other| other.id == item.id) {
        *place = item;
    }
}
