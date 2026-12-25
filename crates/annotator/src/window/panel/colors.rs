//! The colors to draw with.

use eframe::egui::{Painter, Pos2, RectAlign, Stroke, Ui};

use crate::color::StrokeColor;
use crate::editor::Editor;
use crate::window::button::{clickable, explain, was_clicked};
use crate::window::convert::rect;
use crate::window::layout::PanelLayout;
use crate::window::theme::{self, BORDER, TEXT};

pub(super) fn show(ui: &Ui, layout: &PanelLayout, editor: &mut Editor) {
    let current = editor.style().color;
    for (index, color) in StrokeColor::ALL.into_iter().enumerate() {
        let place = rect(layout.color(index));
        let response = clickable(ui, place, color.name());
        let radius = if response.hovered() { 10.0 } else { 9.0 };
        paint(ui.painter(), (place.center(), radius), color, color == current);
        explain(&response, color.name(), RectAlign::BOTTOM);
        if was_clicked(&response) {
            editor.choose_color(color);
        }
    }
}

fn paint(painter: &Painter, (center, radius): (Pos2, f32), color: StrokeColor, is_current: bool) {
    const RING: f32 = 11.0;
    if is_current {
        painter.circle_stroke(center, RING, Stroke::new(2.0, TEXT));
        painter.circle_filled(center, RING - 3.5, theme::color(color));
    } else {
        // Black would not be seen without an edge.
        painter.circle(center, radius, theme::color(color), Stroke::new(1.0, BORDER));
    }
}
