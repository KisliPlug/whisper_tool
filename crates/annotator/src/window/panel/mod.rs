//! The panel on the right: the notes, the look of what is drawn, and saving.

mod actions;
mod colors;
mod note_text;
mod notes;

use eframe::egui::{Align2, Rect, Stroke, Ui};

use super::button::IconButton;
use super::convert::rect;
use super::icons::Icon;
use super::layout::PanelLayout;
use super::theme::{self, LINE, QUIET, TEXT};
use super::{focus, sliders};
use crate::editor::{Editor, Focus, Setting};

pub(super) use actions::Request;
pub(super) use note_text::TEXT_SIZE as NOTE_TEXT_SIZE;

#[derive(Default)]
pub(super) struct Panel {
    notes: notes::NoteList,
}

pub(super) struct ShownPanel {
    pub(super) request: Option<Request>,
    pub(super) fields: Vec<(Focus, Rect)>,
    /// The slider that the user holds with the mouse.
    pub(super) held: Option<Setting>,
}

impl Panel {
    /// `used` is the slider that the keys move.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        layout: &PanelLayout,
        editor: &mut Editor,
        used: Option<Setting>,
    ) -> ShownPanel {
        let whole = rect(layout.whole);
        theme::cover(ui, whole, "panel");
        ui.painter().vline(whole.left() + 0.5, whole.y_range(), Stroke::new(1.0, LINE));
        for divider in layout.dividers {
            ui.painter().rect_filled(rect(divider), 0, LINE);
        }
        show_title(ui, layout, editor);
        let mut fields = Vec::new();
        fields.extend(self.notes.show(ui, rect(layout.notes), editor));
        fields.push(note_text::show(ui, rect(layout.note_text), editor));
        colors::show(ui, layout, editor);
        let held = sliders::show(ui, layout.settings, editor, used);
        ShownPanel { request: actions::show(ui, layout), fields, held }
    }
}

fn show_title(ui: &Ui, layout: &PanelLayout, editor: &mut Editor) {
    let title = rect(layout.title);
    ui.painter().text(title.left_center(), Align2::LEFT_CENTER, "Notes", theme::bold_font(14.0), TEXT);
    let place = rect(layout.new_note);
    if (IconButton { place, icon: Icon::Plus, looks: QUIET, hint: "New note" }).show(ui) {
        editor.add_note();
        focus::forget_typing(ui.ctx(), editor.document().active_note().id);
    }
}
