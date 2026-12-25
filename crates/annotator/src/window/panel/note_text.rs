//! The field for the text of the active note.

use eframe::egui::containers::scroll_area::ScrollBarVisibility;
use eframe::egui::{Frame, Margin, Rect, RichText, ScrollArea, TextEdit, Ui, UiBuilder};

use crate::editor::{Editor, Focus};
use crate::window::focus;
use crate::window::text_fields::ALL_KEYS;
use crate::window::theme;

const HINT: &str = "Note text for the model...";
pub(in crate::window) const TEXT_SIZE: f32 = 14.0;

pub(super) fn show(ui: &mut Ui, place: Rect, editor: &mut Editor) -> (Focus, Rect) {
    let note = editor.document().active_note();
    let (id, mut text) = (note.id, note.text.clone());
    let is_typing = editor.focus() == Focus::NoteText;
    let look = if is_typing { theme::ACTIVE_FIELD } else { theme::FIELD };
    theme::bordered_box(ui.painter(), place, 8, look);
    let (inside, font) = (place.shrink(1.0), theme::font(TEXT_SIZE));
    let mut field = ui.new_child(UiBuilder::new().max_rect(inside));
    let area = ScrollArea::vertical()
        .id_salt(("note text", id))
        .auto_shrink(false)
        .content_margin(Margin::ZERO)
        .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded);
    let response = area.show(&mut field, |ui| {
        ui.visuals_mut().weak_text_color = Some(theme::FAINT);
        let width = ui.available_width();
        let edit = TextEdit::multiline(&mut text)
            .id(focus::note_text_id(id))
            .frame(Frame::NONE.inner_margin(Margin::symmetric(10, 8)))
            .font(font.clone())
            .text_color(look.text)
            .hint_text(RichText::new(HINT).font(font))
            .desired_width(width)
            .desired_rows(1)
            .min_size(inside.size().min(eframe::egui::vec2(width, inside.height())))
            .event_filter(ALL_KEYS);
        edit.show(ui).response.response
    });
    if response.inner.changed() {
        editor.type_note_text(&text);
    }
    focus::follow(&response.inner, Focus::NoteText, editor);
    (Focus::NoteText, place)
}
