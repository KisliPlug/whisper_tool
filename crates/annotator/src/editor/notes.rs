//! Notes and the text fields.

use crate::document::default_name;
use crate::item::{ItemId, NoteId};

use super::{Editor, Focus};

impl Editor {
    /// The new note is the active one, and its name can be typed at once.
    pub fn add_note(&mut self) {
        self.leave_field();
        self.change(|document| document.add_note());
        self.selection.clear();
        self.focus = Focus::NoteName;
    }

    /// Not an undo step.
    pub fn show_note(&mut self, note: NoteId) {
        self.leave_field();
        self.document.activate(note);
        self.selection.clear();
    }

    pub fn edit_note_name(&mut self) {
        self.focus = Focus::NoteName;
    }

    pub fn edit_note_text(&mut self) {
        self.leave_field();
        self.focus = Focus::NoteText;
    }

    /// Selects exactly this item.
    pub fn edit_text(&mut self, item: ItemId) {
        self.leave_field();
        self.selection = vec![item];
        self.focus = Focus::Text(item);
    }

    /// Ends typing. A name that was emptied becomes the usual one again.
    pub fn leave_field(&mut self) {
        if self.focus == Focus::NoteName {
            let note = self.document.active_note_mut();
            if note.name.as_deref() == Some("") {
                note.name = Some(default_name(note.id));
            }
        }
        self.focus = Focus::Picture;
    }

    /// Typed text is never undone together with drawings.
    pub fn type_note_name(&mut self, name: &str) {
        self.document.active_note_mut().name = Some(without_lone_marks(name));
    }

    pub fn type_note_text(&mut self, text: &str) {
        self.document.active_note_mut().text = without_lone_marks(text);
    }

    /// Does nothing when the item is gone or is not a text.
    pub fn type_text(&mut self, item: ItemId, text: &str) {
        if let Some(place) = self.document.item_text_mut(item) {
            *place = without_lone_marks(text);
        }
    }
}

/// An emoji can consist of a sign and an invisible mark behind it. Removing the sign alone leaves the mark, and at
/// the start of a line that would be drawn as a circle of dots.
fn without_lone_marks(text: &str) -> String {
    let lines: Vec<_> =
        text.split('\n').map(|line| line.trim_start_matches(['\u{FE0F}', '\u{20E3}'])).collect();
    lines.join("\n")
}
