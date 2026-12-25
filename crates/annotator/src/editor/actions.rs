//! Undo, clipboard, deleting and recoloring.

use crate::color::StrokeColor;
use crate::geometry::Offset;
use crate::item::{Item, ItemId};
use crate::tool::Tool;

use super::Editor;

/// Pasted items lie this far from the originals, so that they can be seen.
const PASTE_OFFSET: Offset = Offset { x: 28.0, y: 28.0 };

impl Editor {
    pub fn undo(&mut self) {
        self.history.undo(&mut self.document);
        self.forget_hidden_selection();
    }

    pub fn redo(&mut self) {
        self.history.redo(&mut self.document);
        self.forget_hidden_selection();
    }

    /// Keeps what was copied before when nothing is selected.
    pub fn copy(&mut self) {
        if !self.selection.is_empty() {
            self.copied = self.selected_items().cloned().collect();
        }
    }

    pub fn cut(&mut self) {
        self.copy();
        self.delete();
    }

    /// Into the active note, which need not be the one of the originals.
    pub fn paste(&mut self) {
        if self.copied.is_empty() {
            return;
        }
        let note = self.document.active_note().id;
        let mut copies = Vec::new();
        for original in &self.copied {
            self.last_item += 1;
            copies.push(Item { id: ItemId(self.last_item), note, ..original.moved_by(PASTE_OFFSET) });
        }
        self.selection = copies.iter().map(|item| item.id).collect();
        self.change(|document| document.items.extend(copies));
        self.tool = Tool::Select;
    }

    pub fn delete(&mut self) {
        let selection = std::mem::take(&mut self.selection);
        self.change(|document| document.items.retain(|item| !selection.contains(&item.id)));
    }

    /// For the next items and for all selected ones.
    pub fn choose_color(&mut self, color: StrokeColor) {
        self.style.color = color;
        let selection = self.selection.clone();
        self.change(|document| {
            for item in document.items.iter_mut().filter(|item| selection.contains(&item.id)) {
                item.style.color = color;
            }
        });
    }

    /// Removes all items of the active note. Its text stays.
    pub fn clear_note(&mut self) {
        let note = self.document.active_note().id;
        self.change(|document| document.items.retain(|item| item.note != note));
        self.selection.clear();
    }

    /// Undo and redo can take away a selected item or show another note.
    fn forget_hidden_selection(&mut self) {
        let document = &self.document;
        self.selection.retain(|id| document.active_items().any(|item| item.id == *id));
    }
}
