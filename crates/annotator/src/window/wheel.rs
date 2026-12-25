//! Shows the wheel. What a press on it does is decided in [`super::pointer`].

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use eframe::egui::{
    Color32, CursorIcon, Painter, Pos2, Response, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, Vec2, vec2,
};

use super::button::{Button, IconLabel, was_clicked};
use super::convert::{point, position, rect};
use super::icons::Icon;
use super::layout::{WheelLayout, WheelPart, WheelSettingsLayout, WindowLayout};
use super::sliders;
use super::theme::{
    self, ACCENT, ACCENT_FILL, BORDER, FAINT, LINE, Look, PANEL, PLAIN, RAISED, SOFT, TEXT, WHITE, shadow,
    translucent,
};
use crate::color::StrokeColor;
use crate::editor::{Editor, Setting};
use crate::tool::Tool;
use crate::wheel::{CLEAR_DRAWINGS, RingButton, Section};
use crate::workspace::Workspace;

/// On everything that opens the wheel.
pub(super) const HINT: &str = "Tool wheel \u{b7} Space";

const DISC_SHADOW: Shadow = shadow(12, 32, translucent(Color32::BLACK, 55));
const DOT_SHADOW: Shadow = shadow(3, 10, translucent(Color32::BLACK, 50));
/// The button that was last under the pointer is larger by this factor.
const HIGHLIGHT: f32 = 1.12;

const HIGHLIGHTED: Look =
    Look { text: WHITE, border: Color32::from_rgb(0x5f, 0x64, 0x70), background: BORDER };
const CURRENT: Look = Look { text: WHITE, border: ACCENT, background: ACCENT_FILL };

/// `used` is the slider that the keys move. Returns the one that the user holds with the mouse.
pub(super) fn show(
    ui: &Ui,
    layout: &WindowLayout,
    workspace: &mut Workspace,
    used: Option<Setting>,
) -> Option<Setting> {
    let layout = layout.wheel(&workspace.wheel);
    let Some(section) = workspace.wheel.section() else {
        show_closed(ui, layout, &workspace.editor);
        return None;
    };
    // Nothing below the wheel reacts to the pointer.
    let place = rect(layout.whole());
    let whole = ui.interact(place, ui.scope_id().with("disc"), Sense::CLICK | Sense::DRAG);
    let part = whole.hover_pos().and_then(|pointer| layout.part_at(point(pointer), Some(section)));
    paint_disc(ui.painter(), position(layout.anchor));
    if section == Section::Colors {
        paint_colors(ui.painter(), layout, workspace.editor.style().color);
    } else {
        paint_tools(ui.painter(), layout, workspace);
    }
    paint_menu(ui.painter(), layout, (section, part), workspace.editor.style().color);
    paint_dot(ui.painter(), layout, part == Some(WheelPart::Dot));
    let held = match section {
        Section::Settings => show_settings(ui, layout.settings(), &mut workspace.editor, used),
        Section::Tools | Section::Colors => None,
    };
    explain(whole, part, section);
    held
}

/// A small button that floats above the picture. It shows with what the user draws.
fn show_closed(ui: &Ui, layout: WheelLayout, editor: &Editor) {
    let center = position(layout.anchor);
    let radius = WheelLayout::CLOSED_DOT_RADIUS as f32;
    let place = theme::circle_place(center, radius);
    let dot = ui.interact(place, ui.scope_id().with("closed"), Sense::CLICK | Sense::DRAG);
    let (fill, icon) = if dot.hovered() { (RAISED, WHITE) } else { (translucent(PANEL, 88), TEXT) };
    let painter = ui.painter();
    paint_shadow(painter, DOT_SHADOW, center, radius);
    painter.circle(center, radius - 0.5, fill, Stroke::new(1.0, BORDER));
    painter.circle_stroke(center, radius - 2.5, Stroke::new(2.0, theme::color(editor.style().color)));
    Icon::of(editor.tool()).paint(painter, center, 14.0, icon);
    dot.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(HINT);
}

/// Returns the slider that the user holds.
fn show_settings(
    ui: &Ui,
    layout: WheelSettingsLayout,
    editor: &mut Editor,
    used: Option<Setting>,
) -> Option<Setting> {
    const RADIUS: u8 = 12;
    let place = rect(layout.whole);
    ui.interact(place, ui.scope_id().with("settings"), Sense::CLICK | Sense::DRAG);
    ui.painter().add(theme::shadow_shape(DISC_SHADOW, place, RADIUS));
    ui.painter().rect(place, RADIUS, PANEL, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let held = sliders::show(ui, layout.settings(), editor, used);

    let button = Button { place: rect(layout.clear()), radius: 8, looks: PLAIN };
    let (response, color) = button.show(ui, CLEAR_DRAWINGS);
    let font = theme::font(13.0);
    let label = IconLabel { icon: Icon::Eraser, icon_size: 14.0, text: CLEAR_DRAWINGS, font };
    label.paint(ui.painter(), button.place, color);
    if was_clicked(&response) {
        editor.clear_note();
    }
    held
}

/// Below a disc with this middle.
fn paint_shadow(painter: &Painter, shadow: Shadow, center: Pos2, radius: f32) {
    painter.add(theme::shadow_shape(shadow, theme::circle_place(center, radius), radius as u8));
}

fn paint_disc(painter: &Painter, center: Pos2) {
    let radius = WheelLayout::DISC_RADIUS as f32;
    paint_shadow(painter, DISC_SHADOW, center, radius);
    painter.circle(center, radius - 0.5, translucent(PANEL, 96), Stroke::new(1.0, BORDER));
}

fn paint_tools(painter: &Painter, layout: WheelLayout, workspace: &Workspace) {
    const NORMAL: Look = PLAIN.normal;
    let current = RingButton::Tool(workspace.editor.tool());
    let highlighted = workspace.wheel.highlighted();
    for (index, button) in RingButton::all().enumerate() {
        let center = position(layout.button(index));
        let scale = if button == highlighted { HIGHLIGHT } else { 1.0 };
        let look = if button == current {
            CURRENT
        } else if button == highlighted {
            HIGHLIGHTED
        } else {
            NORMAL
        };
        let radius = WheelLayout::BUTTON_RADIUS as f32 * scale;
        painter.circle(center, radius - 0.5, look.background, Stroke::new(1.0, look.border));
        icon_of(button).paint(painter, center, 17.0 * scale, look.text);
        if let RingButton::Tool(tool) = button {
            paint_key(painter, center + Vec2::splat(radius), tool, look.text);
        }
    }
}

/// The key that picks the tool. `corner` is where the bottom right corner of the button would be.
fn paint_key(painter: &Painter, corner: Pos2, tool: Tool, color: Color32) {
    const SIZE: f32 = 15.0;
    const BEYOND: f32 = 2.0;
    let center = corner + Vec2::splat(BEYOND - SIZE / 2.0);
    painter.circle(center, SIZE / 2.0, PANEL, Stroke::new(1.0, BORDER));
    let place = theme::circle_place(center, SIZE / 2.0);
    theme::text_in_middle(painter, place, (tool.letter(), theme::bold_font(9.0)), color);
}

fn paint_colors(painter: &Painter, layout: WheelLayout, current: StrokeColor) {
    let radius = WheelLayout::BUTTON_RADIUS as f32;
    for (index, color) in StrokeColor::ALL.into_iter().enumerate() {
        let center = position(layout.button(index));
        if color == current {
            painter.circle_stroke(center, radius, Stroke::new(2.5, TEXT));
            painter.circle_filled(center, radius - 4.0, theme::color(color));
        } else {
            painter.circle(center, radius - 2.0, theme::color(color), Stroke::new(1.0, BORDER));
        }
    }
}

/// The three sections around the dot.
fn paint_menu(
    painter: &Painter,
    layout: WheelLayout,
    (shown, hovered): (Section, Option<WheelPart>),
    current: StrokeColor,
) {
    let center = position(layout.anchor);
    let radius = WheelLayout::MENU_RADIUS as f32;
    let slices = [
        (Section::Tools, (PI, TAU)),
        (Section::Colors, (FRAC_PI_2, PI)),
        (Section::Settings, (0.0, FRAC_PI_2)),
    ];
    let color = |section| if section == shown { ACCENT } else { SOFT };
    for (section, angles) in slices {
        let is_hovered = hovered == Some(WheelPart::Section(section));
        painter.add(slice(center, radius, angles, if is_hovered { BORDER } else { RAISED }));
        if section == shown {
            painter.add(slice(center, radius, angles, translucent(ACCENT, 16)));
        }
    }
    let line = Stroke::new(1.0, PANEL);
    painter.hline(center.x - radius..=center.x + radius, center.y, line);
    painter.vline(center.x, center.y..=center.y + radius, line);
    painter.circle_stroke(center, radius, Stroke::new(1.0, LINE));

    Icon::Pen.paint(painter, center + vec2(0.0, -36.5), 15.0, color(Section::Tools));
    Icon::Gear.paint(painter, center + vec2(26.0, 26.0), 15.0, color(Section::Settings));
    let sample = center + vec2(-26.0, 26.0);
    painter.circle(sample, 7.0, theme::color(current), Stroke::new(1.5, color(Section::Colors)));
}

/// A part of a disc. The angles go clockwise from the right.
fn slice(center: Pos2, radius: f32, (from, to): (f32, f32), fill: Color32) -> Shape {
    const CORNERS: u32 = 48;
    let on_arc = |index: u32| {
        let angle = from + (to - from) * index as f32 / CORNERS as f32;
        center + radius * Vec2::angled(angle)
    };
    let points = std::iter::once(center).chain((0..=CORNERS).map(on_arc)).collect();
    Shape::convex_polygon(points, fill, Stroke::NONE)
}

/// Closes the wheel.
fn paint_dot(painter: &Painter, layout: WheelLayout, is_hovered: bool) {
    let center = position(layout.anchor);
    let radius = WheelLayout::DOT_RADIUS as f32;
    let (fill, icon) = if is_hovered { (BORDER, WHITE) } else { (PANEL, FAINT) };
    painter.circle(center, radius - 0.5, fill, Stroke::new(1.0, BORDER));
    Icon::Cross.paint(painter, center, 18.0, icon);
}

fn explain(whole: Response, part: Option<WheelPart>, section: Section) {
    let text = match part {
        Some(WheelPart::Dot) => "Close \u{b7} Space".to_owned(),
        Some(WheelPart::Section(Section::Tools)) => "Drawing tools".to_owned(),
        Some(WheelPart::Section(Section::Colors)) => "Colors".to_owned(),
        Some(WheelPart::Section(Section::Settings)) => "Settings".to_owned(),
        Some(WheelPart::Button(index)) if section == Section::Colors => {
            StrokeColor::ALL[index].name().to_owned()
        }
        Some(WheelPart::Button(index)) => {
            let Some(button) = RingButton::all().nth(index) else { return };
            button.hint()
        }
        Some(WheelPart::Settings | WheelPart::Gap) | None => return,
    };
    whole.on_hover_cursor(CursorIcon::PointingHand).on_hover_text_at_pointer(text);
}

fn icon_of(button: RingButton) -> Icon {
    match button {
        RingButton::Tool(tool) => Icon::of(tool),
        RingButton::Clear => Icon::Eraser,
    }
}
