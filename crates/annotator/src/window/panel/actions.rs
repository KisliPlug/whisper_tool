//! The buttons for saving and for giving up.

use eframe::egui::{Align2, RectAlign, Ui};

use crate::export::SaveAs;
use crate::geometry::Area;
use crate::window::button::{Button, IconLabel, explain, was_clicked};
use crate::window::convert::rect;
use crate::window::icons::Icon;
use crate::window::layout::PanelLayout;
use crate::window::theme::{self, CHOSEN, Looks, PLAIN, WHITE, translucent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Request {
    Save(SaveAs),
    Cancel,
}

struct Action {
    place: Area,
    looks: Looks,
    icon: Icon,
    label: &'static str,
    hint: &'static str,
    request: Request,
}

pub(super) fn show(ui: &Ui, layout: &PanelLayout) -> Option<Request> {
    let actions = [
        Action {
            place: layout.save,
            looks: CHOSEN,
            icon: Icon::Save,
            label: "Save",
            hint: "Save \u{b7} Ctrl+S",
            request: Request::Save(SaveAs::Project),
        },
        Action {
            place: layout.save_to_clipboard,
            looks: PLAIN,
            icon: Icon::Clipboard,
            label: "Copy",
            hint: "Save to clipboard \u{b7} Ctrl+Shift+S",
            request: Request::Save(SaveAs::PicturesOnClipboard),
        },
        Action {
            place: layout.save_pictures,
            looks: PLAIN,
            icon: Icon::Picture,
            label: "PNG",
            hint: "Save as PNG",
            request: Request::Save(SaveAs::Pictures),
        },
        Action {
            place: layout.cancel,
            looks: PLAIN,
            icon: Icon::Cross,
            label: "Cancel",
            hint: "Close without saving",
            request: Request::Cancel,
        },
    ];
    let mut request = None;
    for action in actions {
        if action.show(ui) {
            request = Some(action.request);
        }
    }
    let shortcut_place = rect(layout.save).right_center() - eframe::egui::vec2(12.0, 0.0);
    let faint = translucent(WHITE, 65);
    ui.painter().text(shortcut_place, Align2::RIGHT_CENTER, "Ctrl+S", theme::font(11.0), faint);
    request
}

impl Action {
    /// Returns whether it was clicked.
    fn show(&self, ui: &Ui) -> bool {
        let is_main = self.request == Request::Save(SaveAs::Project);
        let (text_size, icon_size) = if is_main { (15.0, 17.0) } else { (13.0, 14.0) };
        let font = if is_main { theme::bold_font(text_size) } else { theme::font(text_size) };
        let button = Button { place: rect(self.place), radius: 8, looks: self.looks };
        let (response, color) = button.show(ui, self.hint);
        IconLabel { icon: self.icon, icon_size, text: self.label, font }.paint(
            ui.painter(),
            button.place,
            color,
        );
        explain(&response, self.hint, RectAlign::TOP);
        was_clicked(&response)
    }
}
