//! The sliders and the switch for snapping. The panel has them, and the wheel too.

use eframe::egui::{Align2, CursorIcon, Painter, Rect, Sense, Ui, pos2, vec2};

use super::button::{IconButton, clickable, was_clicked};
use super::convert::rect;
use super::icons::Icon;
use super::layout::{SettingRow, SettingsLayout};
use super::theme::{self, ACCENT, ACCENT_FILL, BORDER, QUIET, SOFT, TEXT, WHITE, translucent};
use crate::editor::{Editor, Setting};
use crate::shortcuts::Movement;

const KNOB_RADIUS: f32 = 7.0;
const TRACK_HEIGHT: f32 = 4.0;
const TEXT_SIZE: f32 = 13.0;

/// `used` is the slider that the keys move. Returns the one that the user holds with the mouse.
pub(super) fn show(
    ui: &Ui,
    layout: SettingsLayout,
    editor: &mut Editor,
    used: Option<Setting>,
) -> Option<Setting> {
    let mut held = None;
    for (index, setting) in Setting::ALL.into_iter().enumerate() {
        let row = layout.row(index);
        show_step_buttons(ui, row, editor, setting);
        let slider = rect(row.slider);
        let place = pulled_to(ui, slider, setting.label());
        if let Some(place) = place {
            editor.keep_adjusting();
            editor.set(setting, setting.scale().at(place));
            held = Some(setting);
        }
        let value = editor.value_of(setting);
        paint_text(ui.painter(), rect(row.text), setting.label(), value);
        let listens = place.is_some() || used == Some(setting);
        paint_slider(ui.painter(), slider, setting.scale().place_of(value) as f32, listens);
    }
    show_snapping(ui, rect(layout.snapping()), editor);
    held
}

/// The value after one of these keys.
pub(super) fn value_after(movement: Movement, setting: Setting, value: u32) -> u32 {
    let scale = setting.scale();
    match movement {
        Movement::Left | Movement::Down => scale.below(value),
        Movement::Right | Movement::Up => scale.above(value),
        Movement::PageDown => scale.far_below(value),
        Movement::PageUp => scale.far_above(value),
        Movement::Start => scale.lowest,
        Movement::End => scale.highest,
    }
}

fn show_step_buttons(ui: &Ui, row: SettingRow, editor: &mut Editor, setting: Setting) {
    let (scale, value) = (setting.scale(), editor.value_of(setting));
    let steps = [
        (row.minus, Icon::Minus, "Smaller", scale.below(value)),
        (row.plus, Icon::Plus, "Larger", scale.above(value)),
    ];
    for (place, icon, direction, next) in steps {
        let hint = format!("{direction} {}", setting.label().to_lowercase());
        if (IconButton { place: rect(place), icon, looks: QUIET, hint: &hint }).show(ui) {
            editor.set(setting, next);
        }
    }
}

/// The middle of the knob moves between these places.
fn knob_way(slider: Rect) -> Rect {
    slider.shrink2(vec2(KNOB_RADIUS, 0.0))
}

/// Where the user holds the knob, from 0 at the left end to 1 at the right one.
fn pulled_to(ui: &Ui, slider: Rect, name: &str) -> Option<f64> {
    let response = ui.interact(slider, ui.scope_id().with((name, "slider")), Sense::DRAG);
    let held = response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_down());
    let position = response.on_hover_cursor(CursorIcon::PointingHand).interact_pointer_pos()?;
    let way = knob_way(slider);
    held.then(|| f64::from((position.x - way.left()) / way.width()))
}

fn paint_text(painter: &Painter, place: Rect, label: &str, value: u32) {
    let font = theme::font(TEXT_SIZE);
    painter.text(place.left_center(), Align2::LEFT_CENTER, label, font.clone(), SOFT);
    painter.text(place.right_center(), Align2::RIGHT_CENTER, format!("{value} px"), font, TEXT);
}

/// A slider that `listens` reacts to the keys.
fn paint_slider(painter: &Painter, slider: Rect, place: f32, listens: bool) {
    const HALO: f32 = 4.0;
    let way = knob_way(slider);
    let track = Rect::from_center_size(slider.center(), vec2(way.width(), TRACK_HEIGHT));
    let knob = pos2(way.left() + place * way.width(), slider.center().y);
    painter.rect_filled(track, TRACK_HEIGHT / 2.0, BORDER);
    painter.rect_filled(track.with_max_x(knob.x), TRACK_HEIGHT / 2.0, ACCENT);
    if listens {
        painter.circle_filled(knob, KNOB_RADIUS + HALO, translucent(ACCENT, 28));
    }
    painter.circle_filled(knob, KNOB_RADIUS, TEXT);
}

fn show_snapping(ui: &Ui, place: Rect, editor: &mut Editor) {
    const LABEL: &str = "Snap to grid";
    const WIDTH: f32 = 34.0;
    const HEIGHT: f32 = 18.0;
    let response = clickable(ui, place, LABEL);
    if was_clicked(&response) {
        editor.toggle_snapping();
    }
    let is_on = editor.grid().snapping;
    let painter = ui.painter();
    let color = if response.hovered() { TEXT } else { SOFT };
    painter.text(place.left_center(), Align2::LEFT_CENTER, LABEL, theme::font(TEXT_SIZE), color);

    let center = pos2(place.right() - WIDTH / 2.0, place.center().y);
    let switch = Rect::from_center_size(center, vec2(WIDTH, HEIGHT));
    let (fill, knob, side) = if is_on { (ACCENT_FILL, WHITE, 1.0) } else { (BORDER, SOFT, -1.0) };
    painter.rect_filled(switch, HEIGHT / 2.0, fill);
    let knob_place = center + vec2(side * (WIDTH - HEIGHT) / 2.0, 0.0);
    painter.circle_filled(knob_place, HEIGHT / 2.0 - 3.0, knob);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_a_slider_within_its_limits() {
        let moved = |movement, value| value_after(movement, Setting::FontSize, value);
        assert_eq!(moved(Movement::Right, 20), 22);
        assert_eq!(moved(Movement::Up, 96), 96);
        assert_eq!(moved(Movement::Left, 20), 18);
        assert_eq!(moved(Movement::Down, 10), 10);
        // About a tenth of the slider.
        assert_eq!(moved(Movement::PageUp, 20), 28);
        assert_eq!(moved(Movement::PageDown, 20), 12);
        assert_eq!(moved(Movement::Start, 20), 10);
        assert_eq!(moved(Movement::End, 20), 96);
    }
}
