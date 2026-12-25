//! Things to click.

use eframe::egui::{
    Color32, CursorIcon, FontId, Painter, PointerButton, Rect, RectAlign, Response, Role, Sense, Tooltip, Ui,
    WidgetInfo, pos2,
};

use super::icons::Icon;
use super::theme::{self, Looks};

/// Something to click. The keyboard cannot reach it, because letters belong to the tools and to the text fields.
pub(super) fn clickable(ui: &Ui, place: Rect, name: &str) -> Response {
    let response = ui.interact(place, ui.scope_id().with(name), Sense::CLICK | Sense::DRAG);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Whether the button was pressed and released above it, however far the pointer went and however long it took.
/// The toolkit takes a slow or an unsteady click for a drag.
pub(super) fn was_clicked(button: &Response) -> bool {
    button.clicked() || (button.drag_stopped_by(PointerButton::Primary) && button.contains_pointer())
}

/// Shows a text next to something after the pointer has rested on it for a while.
pub(super) fn explain(response: &Response, hint: &str, side: RectAlign) {
    let mut tooltip = Tooltip::for_enabled(response);
    tooltip.popup = tooltip.popup.align(side);
    tooltip.show(|ui| ui.label(hint));
}

pub(super) struct Button {
    pub(super) place: Rect,
    pub(super) radius: u8,
    pub(super) looks: Looks,
}

impl Button {
    /// Draws the box of the button. Returns the color for its content as well.
    pub(super) fn show(&self, ui: &Ui, name: &str) -> (Response, Color32) {
        let response = clickable(ui, self.place, name);
        let look = if response.is_pointer_button_down_on() && response.contains_pointer() {
            self.looks.pressed
        } else if response.hovered() {
            self.looks.hovered
        } else {
            self.looks.normal
        };
        theme::bordered_box(ui.painter(), self.place, self.radius, look);
        (response, look.text)
    }
}

/// A button with nothing but an icon. A hint tells what it does.
pub(super) struct IconButton<'a> {
    pub(super) place: Rect,
    pub(super) icon: Icon,
    pub(super) looks: Looks,
    pub(super) hint: &'a str,
}

impl IconButton<'_> {
    /// Returns whether it was clicked.
    pub(super) fn show(self, ui: &Ui) -> bool {
        self.show_with_hint(ui, RectAlign::BOTTOM)
    }

    /// Among buttons that stand below each other: the hint does not cover the next one.
    pub(super) fn show_in_column(self, ui: &Ui) -> bool {
        self.show_with_hint(ui, RectAlign::RIGHT)
    }

    fn show_with_hint(self, ui: &Ui, side: RectAlign) -> bool {
        const RADIUS: u8 = 6;
        let button = Button { place: self.place, radius: RADIUS, looks: self.looks };
        let (response, color) = button.show(ui, self.hint);
        let size = (self.place.height() * 0.5).round();
        self.icon.paint(ui.painter(), self.place.center(), size, color);
        explain(&response, self.hint, side);
        was_clicked(&response)
    }
}

/// An icon with a label next to it.
pub(super) struct IconLabel<'a> {
    pub(super) icon: Icon,
    pub(super) icon_size: f32,
    pub(super) text: &'a str,
    pub(super) font: FontId,
}

impl IconLabel<'_> {
    /// Both together in the middle of the place.
    pub(super) fn paint(self, painter: &Painter, place: Rect, color: Color32) {
        const GAP: f32 = 6.0;
        let Self { icon, icon_size, text, font } = self;
        let label = painter.layout_no_wrap(text.to_owned(), font, color);
        let width = icon_size + GAP + label.size().x;
        let left = place.center().x - width / 2.0;
        icon.paint(painter, pos2(left + icon_size / 2.0, place.center().y), icon_size, color);
        let label_corner = pos2(left + icon_size + GAP, place.center().y - label.size().y / 2.0);
        painter.galley(label_corner, label, color);
    }
}
