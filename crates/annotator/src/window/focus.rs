//! The keyboard focus. The editor decides which text field has it, and the window toolkit follows.

use eframe::egui::text_edit::TextEditState;
use eframe::egui::{Context, Id, Response};

use crate::editor::{Editor, Focus};
use crate::item::{ItemId, NoteId};

/// Every note has fields of its own, so that nobody undoes the typing in another note.
pub(super) fn note_text_id(note: NoteId) -> Id {
    Id::unique(("note text", note))
}

pub(super) fn note_name_id(note: NoteId) -> Id {
    Id::unique(("note name", note))
}

pub(super) fn text_id(item: ItemId) -> Id {
    Id::unique(("text", item))
}

/// `None` for the picture.
fn focused_field(editor: &Editor) -> Option<Id> {
    let note = editor.document().active_note().id;
    match editor.focus() {
        Focus::Picture => None,
        Focus::NoteText => Some(note_text_id(note)),
        Focus::NoteName => Some(note_name_id(note)),
        Focus::Text(item) => Some(text_id(item)),
    }
}

/// Call it before the text fields are shown.
pub(super) fn give(context: &Context, editor: &Editor) {
    let Some(field) = focused_field(editor) else {
        context.memory_mut(|memory| memory.stop_text_input());
        return;
    };
    if !context.memory(|memory| memory.has_focus(field)) {
        // The caret starts at the end, wherever it was the last time.
        TextEditState::default().store(context, field);
        context.memory_mut(|memory| memory.request_focus(field));
    }
}

/// A new note can get the number of a removed one, but not what was typed there.
pub(super) fn forget_typing(context: &Context, note: NoteId) {
    TextEditState::default().store(context, note_text_id(note));
}

/// Whether the editor and the window toolkit agree. Otherwise another frame is needed.
pub(super) fn is_right(context: &Context, editor: &Editor) -> bool {
    let shown = context.memory(|memory| memory.focused());
    focused_field(editor).is_none_or(|field| shown == Some(field))
}

/// Tells the editor when a press has given the focus to this field.
pub(super) fn follow(response: &Response, focus: Focus, editor: &mut Editor) {
    if !response.has_focus() || editor.focus() == focus {
        return;
    }
    match focus {
        Focus::Picture => editor.leave_field(),
        Focus::NoteText => editor.edit_note_text(),
        Focus::NoteName => editor.edit_note_name(),
        Focus::Text(item) => editor.edit_text(item),
    }
}
