//! The list of the notes. The name of the active one can be changed in its row.

use std::sync::Arc;

use eframe::egui::containers::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    Color32, Frame, Galley, Margin, Painter, Rect, RectAlign, ScrollArea, Sense, TextEdit, Ui, UiBuilder,
    pos2, vec2,
};

use crate::document::Note;
use crate::editor::{Editor, Focus};
use crate::item::NoteId;
use crate::window::button::{Button, explain, was_clicked};
use crate::window::focus;
use crate::window::icons::Icon;
use crate::window::layout::PanelLayout;
use crate::window::text_fields::ALL_KEYS;
use crate::window::theme::{self, ACCENT_FILL, FAINT, PLAIN, QUIET, RAISED, SOFT, WHITE};

const RADIUS: u8 = 6;
const TEXT_SIZE: f32 = 14.0;
/// Of the number at the start of a row.
const BADGE: f32 = 20.0;
const PADDING: f32 = 7.0;
/// Where the name starts in its row.
const NAME_LEFT: f32 = PADDING + BADGE + 9.0;
const PEN: f32 = 13.0;

#[derive(Default)]
pub(super) struct NoteList {
    /// The active note when the list was shown last.
    active: Option<NoteId>,
}

impl NoteList {
    /// Returns the field for the name while the user changes it.
    pub(super) fn show(&mut self, ui: &mut Ui, place: Rect, editor: &mut Editor) -> Option<(Focus, Rect)> {
        const STEP: f32 = PanelLayout::NOTE_STEP as f32;
        const HEIGHT: f32 = PanelLayout::NOTE_HEIGHT as f32;
        let count = editor.document().notes().len();
        let height = count as f32 * STEP - (STEP - HEIGHT);
        let active = editor.document().active_note().id;
        let has_changed = self.active.replace(active) != Some(active);

        let mut list = ui.new_child(UiBuilder::new().max_rect(place));
        let area = ScrollArea::new([false, height > place.height()])
            .id_salt("notes")
            .auto_shrink(false)
            .content_margin(Margin::ZERO)
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible);
        area.show(&mut list, |ui| {
            let whole = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), height));
            ui.allocate_rect(whole, Sense::hover());
            let mut field = None;
            for index in 0..count {
                let top = whole.top() + index as f32 * STEP;
                let row = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), HEIGHT));
                if has_changed && editor.document().notes()[index].id == active {
                    ui.scroll_to_rect_animation(row, None, ScrollAnimation::none());
                }
                field = field.or(show_row(ui, row, index, editor));
            }
            field.map(|(focus, row): (Focus, Rect)| (focus, row.intersect(ui.clip_rect())))
        })
        .inner
    }
}

fn show_row(ui: &mut Ui, row: Rect, index: usize, editor: &mut Editor) -> Option<(Focus, Rect)> {
    let note = &editor.document().notes()[index];
    let (id, name) = (note.id, note.display_name());
    let is_active = id == editor.document().active_note().id;
    if is_active && editor.focus() == Focus::NoteName {
        show_field(ui, row, index, editor);
        return Some((Focus::NoteName, row));
    }
    let looks = if is_active { PLAIN } else { QUIET };
    let (response, color) =
        Button { place: row, radius: RADIUS, looks }.show(ui, &format!("Note {}", index + 1));
    paint_badge(ui.painter(), row, index, is_active);
    let mut right = row.right() - PADDING;
    if is_active {
        Icon::Pen.paint(ui.painter(), pos2(right - PEN / 2.0, row.center().y), PEN, FAINT);
        right -= PEN + PADDING;
    }
    let text = cut_name(ui, &name, right - row.left() - NAME_LEFT, color);
    let is_cut = text.elided;
    ui.painter().galley(pos2(row.left() + NAME_LEFT, row.center().y - text.size().y / 2.0), text, color);

    if is_active || is_cut {
        let hint = if is_active { format!("Rename {name}") } else { name };
        explain(&response, &hint, RectAlign::BOTTOM_START);
    }
    if was_clicked(&response) {
        if is_active {
            editor.edit_note_name();
        } else {
            editor.show_note(id);
        }
    }
    None
}

fn paint_badge(painter: &Painter, row: Rect, index: usize, is_active: bool) {
    let center = pos2(row.left() + PADDING + BADGE / 2.0, row.center().y);
    let place = theme::circle_place(center, BADGE / 2.0);
    let (fill, text) = if is_active { (ACCENT_FILL, WHITE) } else { (RAISED, SOFT) };
    painter.rect_filled(place, 5, fill);
    theme::text_in_middle(painter, place, (index + 1, theme::bold_font(11.0)), text);
}

/// Long names end with three dots.
fn cut_name(ui: &Ui, name: &str, width: f32, color: Color32) -> Arc<Galley> {
    let format = TextFormat { font_id: theme::font(TEXT_SIZE), color, ..TextFormat::default() };
    let mut job = LayoutJob::single_section(name.to_owned(), format);
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The name stays where it was while somebody changes it.
fn show_field(ui: &mut Ui, row: Rect, index: usize, editor: &mut Editor) {
    let note = editor.document().active_note();
    let (id, mut name) = (focus::note_name_id(note.id), typed_name(note));
    theme::bordered_box(ui.painter(), row, RADIUS, theme::ACTIVE_FIELD);
    paint_badge(ui.painter(), row, index, true);
    let place = row.shrink(1.0).with_min_x(row.left() + NAME_LEFT);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&theme::font(TEXT_SIZE)));
    let above = ((place.height() - height) / 2.0).max(0.0) as i8;
    let mut field = ui.new_child(UiBuilder::new().max_rect(place));
    let edit = TextEdit::singleline(&mut name)
        .id(id)
        .frame(Frame::NONE.inner_margin(Margin { left: 0, right: PADDING as i8, top: above, bottom: above }))
        .font(theme::font(TEXT_SIZE))
        .text_color(theme::ACTIVE_FIELD.text)
        .desired_width(place.width())
        .min_size(place.size())
        .event_filter(ALL_KEYS);
    let response = edit.show(&mut field).response.response;
    if response.changed() {
        editor.type_note_name(&name);
    }
    focus::follow(&response, Focus::NoteName, editor);
}

/// The name in the field may be empty while somebody types.
fn typed_name(note: &Note) -> String {
    note.name.clone().unwrap_or_else(|| note.display_name())
}
