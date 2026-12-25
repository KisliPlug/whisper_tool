//! The column with the tools.

use eframe::egui::{Align2, Rect, Stroke, Ui, vec2};

use super::button::IconButton;
use super::convert::rect;
use super::icons::Icon;
use super::layout::ToolColumnLayout;
use super::theme::{self, CHOSEN, DISABLED, FAINT, LINE, MARKED, QUIET, WHITE, translucent};
use super::wheel;
use crate::tool::Tool;
use crate::wheel::{CLEAR_DRAWINGS, RingButton};
use crate::workspace::{Command, Workspace};

pub(super) fn show(ui: &Ui, layout: ToolColumnLayout, workspace: &mut Workspace) {
    let whole = rect(layout.whole);
    theme::cover(ui, whole, "tool column");
    ui.painter().vline(whole.right() - 0.5, whole.y_range(), Stroke::new(1.0, LINE));
    ui.painter().rect_filled(rect(layout.divider()), 0, LINE);
    for (index, button) in RingButton::all().enumerate() {
        let place = rect(layout.ring_button(index));
        match button {
            RingButton::Tool(tool) => show_tool(ui, place, tool, workspace),
            RingButton::Clear => show_eraser(ui, place, workspace),
        }
    }
    let looks = if workspace.wheel.section().is_some() { MARKED } else { QUIET };
    let place = rect(layout.wheel());
    if (IconButton { place, icon: Icon::Wheel, looks, hint: wheel::HINT }).show_in_column(ui) {
        workspace.run(Command::ToggleWheel);
    }
}

fn show_tool(ui: &Ui, place: Rect, tool: Tool, workspace: &mut Workspace) {
    let is_current = workspace.editor.tool() == tool;
    let looks = if is_current { CHOSEN } else { QUIET };
    let hint = RingButton::Tool(tool).hint();
    if (IconButton { place, icon: Icon::of(tool), looks, hint: &hint }).show_in_column(ui) {
        workspace.run(Command::ChooseTool(tool));
    }
    let color = if is_current { translucent(WHITE, 75) } else { FAINT };
    let corner = place.right_bottom() - vec2(4.0, 2.0);
    ui.painter().text(corner, Align2::RIGHT_BOTTOM, tool.letter(), theme::font(9.0), color);
}

fn show_eraser(ui: &Ui, place: Rect, workspace: &mut Workspace) {
    let is_empty = workspace.editor.document().active_items().next().is_none();
    let looks = if is_empty { DISABLED } else { QUIET };
    if (IconButton { place, icon: Icon::Eraser, looks, hint: CLEAR_DRAWINGS }).show_in_column(ui) {
        workspace.editor.clear_note();
    }
}
