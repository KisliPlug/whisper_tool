//! Everything the user has put on the picture: notes and the items drawn for them.

use crate::item::{Item, ItemId, NoteId, Shape};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: NoteId,
    /// `None` until the user gives a name.
    pub name: Option<String>,
    /// Text for whoever reads `annotations.json`. It is not drawn.
    pub text: String,
}

impl Note {
    /// While somebody types, the name may be empty.
    pub fn display_name(&self) -> String {
        self.name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| default_name(self.id))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// Never empty.
    notes: Vec<Note>,
    /// A place in the list of notes.
    active: usize,
    /// Of all notes, in the order of drawing.
    pub items: Vec<Item>,
}

impl Default for Document {
    fn default() -> Self {
        let first = Note { id: NoteId(1), name: None, text: String::new() };
        Self { notes: vec![first], active: 0, items: Vec::new() }
    }
}

impl Document {
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn active_note(&self) -> &Note {
        &self.notes[self.active]
    }

    pub fn active_note_mut(&mut self) -> &mut Note {
        &mut self.notes[self.active]
    }

    /// Does nothing for a note that does not exist.
    pub fn activate(&mut self, note: NoteId) {
        if let Some(place) = self.notes.iter().position(|existing| existing.id == note) {
            self.active = place;
        }
    }

    /// Adds an empty note with the next number and makes it the active one.
    pub fn add_note(&mut self) {
        let highest = self.notes.iter().map(|note| note.id.0).max().unwrap_or(0);
        let id = NoteId(highest + 1);
        self.active = self.notes.len();
        self.notes.push(Note { id, name: Some(default_name(id)), text: String::new() });
    }

    pub fn items_of(&self, note: NoteId) -> impl DoubleEndedIterator<Item = &Item> {
        self.items.iter().filter(move |item| item.note == note)
    }

    /// Only these are visible and can be picked.
    pub fn active_items(&self) -> impl DoubleEndedIterator<Item = &Item> {
        self.items_of(self.active_note().id)
    }

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// The text of a text item; `None` for any other item.
    pub fn item_text_mut(&mut self, id: ItemId) -> Option<&mut String> {
        self.items.iter_mut().find(|item| item.id == id).and_then(text_mut)
    }

    /// Notes with a drawing or with a text that is more than blanks.
    pub fn notes_with_content(&self) -> impl Iterator<Item = &Note> {
        self.notes
            .iter()
            .filter(|note| !note.text.trim().is_empty() || self.items_of(note.id).next().is_some())
    }

    /// Takes over what was typed since: the history brings back notes and items, not old texts.
    pub(crate) fn keep_typed_text(&mut self, current: &Self) {
        for note in &mut self.notes {
            if let Some(live) = current.note(note.id) {
                note.text.clone_from(&live.text);
                note.name.clone_from(&live.name);
            }
        }
        for item in &mut self.items {
            let live = current.item(item.id).map(|item| &item.shape);
            if let (Some(text), Some(Shape::Text(live))) = (text_mut(item), live) {
                text.clone_from(&live.text);
            }
        }
    }

    fn note(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }
}

pub(crate) fn default_name(id: NoteId) -> String {
    format!("Note {}", id.0)
}

fn text_mut(item: &mut Item) -> Option<&mut String> {
    match &mut item.shape {
        Shape::Text(text) => Some(&mut text.text),
        _ => None,
    }
}
