//! The bar below the picture: undo, the size of the picture and the zoom.

use eframe::egui::{Align2, RectAlign, Stroke, Ui};

use super::button::{Button, IconButton, explain, was_clicked};
use super::convert::rect;
use super::icons::Icon;
use super::layout::StatusBarLayout;
use super::theme::{self, DISABLED, FAINT, LINE, MARKED, QUIET};
use crate::workspace::{Command, Workspace};

const TEXT_SIZE: f32 = 13.0;

/// `picture` is its width and height in pixels.
pub(super) fn show(ui: &Ui, layout: StatusBarLayout, picture: (f64, f64), workspace: &mut Workspace) {
    let whole = rect(layout.whole);
    theme::cover(ui, whole, "status bar");
    ui.painter().hline(whole.x_range(), whole.top() + 0.5, Stroke::new(1.0, LINE));
    let size = format!("{} \u{d7} {} px", picture.0, picture.1);
    let size_place = rect(layout.picture_size());
    ui.painter().text(size_place.left_center(), Align2::LEFT_CENTER, size, theme::font(TEXT_SIZE), FAINT);
    if let Some(command) = clicked(ui, layout, workspace) {
        workspace.run(command);
    }
}

fn clicked(ui: &Ui, layout: StatusBarLayout, workspace: &Workspace) -> Option<Command> {
    let history = workspace.editor.history();
    let possible = |steps: usize| if steps > 0 { QUIET } else { DISABLED };
    let fit = if workspace.zoom.follows_window() { MARKED } else { QUIET };
    let buttons = [
        (layout.undo(), Icon::Undo, possible(history.undo_steps()), "Undo \u{b7} Ctrl+Z", Command::Undo),
        (layout.redo(), Icon::Redo, possible(history.redo_steps()), "Redo \u{b7} Ctrl+Y", Command::Redo),
        (layout.zoom_out(), Icon::Minus, QUIET, "Zoom out \u{b7} Ctrl+\u{2212}", Command::ZoomOut),
        (layout.zoom_in(), Icon::Plus, QUIET, "Zoom in \u{b7} Ctrl++", Command::ZoomIn),
        (layout.fit(), Icon::Fit, fit, "Fit to window", Command::FitZoom),
    ];
    let mut command = None;
    for (place, icon, looks, hint, when_clicked) in buttons {
        if (IconButton { place: rect(place), icon, looks, hint }).show(ui) {
            command = Some(when_clicked);
        }
    }
    let button = Button { place: rect(layout.zoom()), radius: 6, looks: QUIET };
    let (response, color) = button.show(ui, "Actual size");
    let percent = format!("{:.0} %", workspace.zoom.factor() * 100.0);
    theme::text_in_middle(ui.painter(), button.place, (percent, theme::font(TEXT_SIZE)), color);
    explain(&response, "Actual size \u{b7} Ctrl+0", RectAlign::TOP);
    if was_clicked(&response) { Some(Command::ResetZoom) } else { command }
}
