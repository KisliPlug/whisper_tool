//! Text fields without a look of their own, above the texts of the picture.
//!
//! What is typed is drawn together with the other items. The fields only show the caret and what is marked.

use std::sync::Arc;

use eframe::egui::text::TextFormat;
use eframe::egui::{self, Color32, EventFilter, Rect, Response, Stroke, TextBuffer, TextEdit, Ui, UiBuilder};

use super::focus;
use super::panel::NOTE_TEXT_SIZE;
use super::theme::{self, translucent};
use super::view::PictureView;
use crate::editor::{Editor, Focus};
use crate::geometry::Area;
use crate::item::{Item, ItemId, Shape, Style, TextBox};
use crate::render::{NARROWEST_BOX, TextPainter, text_format};

const HINT: &str = "Type...";
const HINT_OPACITY: u32 = 55;

/// Text fields keep all keys that would otherwise move the focus.
pub(super) const ALL_KEYS: EventFilter =
    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };

/// Returns where the fields can be seen. A field is as large as its text, but not smaller than its box.
pub(super) fn show(
    ui: &mut Ui,
    view: PictureView,
    editor: &mut Editor,
    painter: &mut TextPainter,
) -> Vec<(Focus, Rect)> {
    let texts: Vec<_> = editor.document().active_items().filter_map(text_of).collect();
    let mut fields = Vec::with_capacity(texts.len());
    for (item, style, mut text) in texts {
        let response = show_field(ui, view, (item, style, &mut text), painter);
        if response.changed() {
            editor.type_text(item, &text.text);
        }
        focus::follow(&response, Focus::Text(item), editor);
        fields.push((Focus::Text(item), response.interact_rect));
    }
    fields
}

/// An empty text shows where it is. The box cuts off what it has no room for.
pub(super) fn paint_hint(ui: &Ui, view: PictureView, style: Style, text: &TextBox) {
    let TextBox { area, .. } = *text;
    let (width, height) = (area.width.max(NARROWEST_BOX), area.height.max(NARROWEST_BOX));
    let place = view.area_to_window(Area { width, height, ..area });
    let format = text_format(style, view.scale);
    let color = translucent(theme::color(style.color), HINT_OPACITY);
    let mut job = egui::text::LayoutJob::single_section(HINT.to_owned(), TextFormat { color, ..format });
    job.wrap.max_width = place.width();
    let hint = ui.fonts_mut(|fonts| fonts.layout_job(job));
    ui.painter().with_clip_rect(place.intersect(ui.clip_rect())).galley(place.min, hint, color);
}

/// Of the field with the focus, in points of the window.
pub(super) fn line_height(ui: &Ui, focus: Focus, view: PictureView, editor: &Editor) -> f32 {
    let text = match focus {
        Focus::Text(item) => editor.document().item(item).and_then(text_of),
        _ => None,
    };
    let format = match text {
        Some((_, style, _)) => text_format(style, view.scale),
        None => TextFormat { font_id: theme::font(NOTE_TEXT_SIZE), ..TextFormat::default() },
    };
    format.line_height.unwrap_or_else(|| ui.fonts_mut(|fonts| fonts.row_height(&format.font_id)))
}

fn text_of(item: &Item) -> Option<(ItemId, Style, TextBox)> {
    match &item.shape {
        Shape::Text(text) => Some((item.id, item.style, text.clone())),
        _ => None,
    }
}

fn show_field(
    ui: &mut Ui,
    view: PictureView,
    (item, style, text): (ItemId, Style, &mut TextBox),
    painter: &mut TextPainter,
) -> Response {
    if text.text.is_empty() {
        paint_hint(ui, view, style, text);
    }
    let area = text.area;
    let place = view.area_to_window(area);
    let format = TextFormat { color: Color32::TRANSPARENT, ..text_format(style, view.scale) };
    let pixels_per_point = ui.pixels_per_point();
    // Nobody sees these letters. The fonts of the window would still keep them for every zoom.
    let mut lay_out = |_: &Ui, typed: &dyn TextBuffer, _: f32| {
        let typed = TextBox { area, text: typed.as_str().to_owned() };
        Arc::new(painter.lay_out(&typed, style, &format, pixels_per_point))
    };
    let mut field = ui.new_child(UiBuilder::new().max_rect(place));
    use_color(&mut field, theme::color(style.color));
    TextEdit::multiline(&mut text.text)
        .id(focus::text_id(item))
        .frame(egui::Frame::NONE)
        .desired_width(place.width())
        .desired_rows(1)
        .min_size(place.size())
        .event_filter(ALL_KEYS)
        .layouter(&mut lay_out)
        .show(&mut field)
        .response
        .response
}

/// The marked text stays readable below the field.
fn use_color(ui: &mut Ui, color: Color32) {
    // The theme would make small boxes higher.
    ui.spacing_mut().interact_size.y = 0.0;
    let visuals = ui.visuals_mut();
    visuals.text_cursor.stroke.color = color;
    visuals.selection.bg_fill = translucent(theme::ACCENT, 30);
    visuals.selection.stroke = Stroke::new(0.0, Color32::TRANSPARENT);
}
