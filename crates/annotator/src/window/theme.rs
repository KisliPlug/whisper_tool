//! Colors, fonts, and what is painted alike in several places.

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::epaint::RectShape;
use eframe::egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Sense, Shadow, Stroke,
    StrokeKind, Ui, Vec2, Visuals,
};

use crate::color::StrokeColor;

/// The family with the bold letters.
pub(super) const BOLD: &str = "Bold";

/// Behind the picture.
pub(super) const STAGE: Color32 = rgb(0x14_15_17);
/// The columns on both sides, and the bar below the picture.
pub(super) const PANEL: Color32 = rgb(0x1c_1d_21);
/// Buttons and other things that lie on a panel.
pub(super) const RAISED: Color32 = rgb(0x26_28_2d);
const RAISED_HOVERED: Color32 = rgb(0x30_33_3a);
const RAISED_PRESSED: Color32 = rgb(0x3b_3e_47);
/// Between the parts of the window.
pub(super) const LINE: Color32 = rgb(0x2c_2e_34);
/// Around things that lie on a panel or on the picture.
pub(super) const BORDER: Color32 = rgb(0x3a_3d_45);

pub(super) const TEXT: Color32 = rgb(0xe8_e9_ec);
/// Icons, and what is less important.
pub(super) const SOFT: Color32 = rgb(0xb7_bb_c6);
pub(super) const FAINT: Color32 = rgb(0x80_86_93);

pub(super) const ACCENT: Color32 = rgb(0x2d_d4_bf);
/// Dark enough for white letters.
pub(super) const ACCENT_FILL: Color32 = rgb(0x0d_85_7a);
pub(super) const WHITE: Color32 = Color32::WHITE;

const fn rgb(code: u32) -> Color32 {
    let [_, red, green, blue] = code.to_be_bytes();
    Color32::from_rgb(red, green, blue)
}

/// `opacity` in percent.
pub(super) const fn translucent(color: Color32, opacity: u32) -> Color32 {
    let alpha = (opacity * 255 / 100) as u8;
    Color32::from_rgba_unmultiplied_const(color.r(), color.g(), color.b(), alpha)
}

#[derive(Clone, Copy)]
pub(super) struct Look {
    /// Of the letters and the icon.
    pub(super) text: Color32,
    pub(super) border: Color32,
    pub(super) background: Color32,
}

impl Look {
    const fn flat(text: Color32, background: Color32) -> Self {
        Self { text, border: background, background }
    }
}

/// How a button changes with the pointer.
#[derive(Clone, Copy)]
pub(super) struct Looks {
    pub(super) normal: Look,
    pub(super) hovered: Look,
    pub(super) pressed: Look,
}

/// Has no box until the pointer is there.
pub(super) const QUIET: Looks = Looks {
    normal: Look::flat(SOFT, Color32::TRANSPARENT),
    hovered: Look::flat(TEXT, RAISED_HOVERED),
    pressed: Look::flat(WHITE, RAISED_PRESSED),
};
/// Something that is switched on.
pub(super) const MARKED: Looks = Looks {
    normal: Look::flat(ACCENT, translucent(ACCENT, 14)),
    hovered: Look::flat(ACCENT, translucent(ACCENT, 22)),
    pressed: Look::flat(ACCENT, translucent(ACCENT, 30)),
};
/// What is in use now, and the most important button.
pub(super) const CHOSEN: Looks = Looks {
    normal: Look::flat(WHITE, ACCENT_FILL),
    hovered: Look::flat(WHITE, rgb(0x0f_96_89)),
    pressed: Look::flat(WHITE, rgb(0x0a_6c_63)),
};
pub(super) const PLAIN: Looks = Looks {
    normal: Look { text: TEXT, border: BORDER, background: RAISED },
    hovered: Look { text: WHITE, border: rgb(0x4a_4e_58), background: RAISED_HOVERED },
    pressed: Look { text: WHITE, border: rgb(0x4a_4e_58), background: RAISED_PRESSED },
};
const NOTHING_TO_DO: Look = Look::flat(rgb(0x4c_50_5a), Color32::TRANSPARENT);
pub(super) const DISABLED: Looks =
    Looks { normal: NOTHING_TO_DO, hovered: NOTHING_TO_DO, pressed: NOTHING_TO_DO };

pub(super) const FIELD: Look = Look { text: TEXT, border: BORDER, background: STAGE };
/// While somebody types there.
pub(super) const ACTIVE_FIELD: Look = Look { border: ACCENT, ..FIELD };
pub(super) const FAILURE: Look = Look::flat(rgb(0xff_dc_dc), rgb(0x5c_22_28));

/// What the toolkit paints by itself: hints, scroll bars, marked text.
pub(super) fn apply(visuals: &mut Visuals) {
    visuals.panel_fill = STAGE;
    visuals.window_fill = RAISED;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.popup_shadow = shadow(4, 12, translucent(Color32::BLACK, 45));
    visuals.selection.bg_fill = translucent(ACCENT, 32);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT);
    // Below the handles of the scroll bars.
    visuals.extreme_bg_color = Color32::TRANSPARENT;
    let handles = [
        (&mut visuals.widgets.inactive, rgb(0x4a_4e_58)),
        (&mut visuals.widgets.hovered, rgb(0x5f_64_70)),
        (&mut visuals.widgets.active, rgb(0x76_7c_8a)),
    ];
    for (widget, color) in handles {
        widget.bg_fill = color;
        widget.corner_radius = CornerRadius::same(4);
    }
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
}

pub(super) fn color(color: StrokeColor) -> Color32 {
    let [red, green, blue] = color.rgb();
    Color32::from_rgb(red, green, blue)
}

pub(super) fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub(super) fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// The background of a part of the window. Nothing below it reacts to the pointer.
pub(super) fn cover(ui: &Ui, place: Rect, name: &str) {
    ui.interact(place, ui.scope_id().with(name), Sense::CLICK | Sense::DRAG);
    ui.painter().rect_filled(place, 0, PANEL);
}

/// The border lies inside of the place.
pub(super) fn bordered_box(painter: &Painter, place: Rect, radius: u8, look: Look) {
    painter.rect(place, radius, look.background, Stroke::new(1.0, look.border), StrokeKind::Inside);
}

pub(super) fn text_in_middle(
    painter: &Painter,
    place: Rect,
    (text, font): (impl ToString, FontId),
    color: Color32,
) {
    painter.text(place.center(), Align2::CENTER_CENTER, text, font, color);
}

/// Without a sharp edge, and moved down.
pub(super) const fn shadow(down: i8, blur: u8, color: Color32) -> Shadow {
    Shadow { offset: [0, down], blur, spread: 0, color }
}

/// `shadow` of something in this place.
///
/// Rounding errors in the place make egui paint a part of a round edge twice, which is seen as a dark line.
/// Multiples of 1/32 have none.
pub(super) fn shadow_shape(shadow: Shadow, place: Rect, corner_radius: u8) -> RectShape {
    shadow.as_shape(place.round_ui(), corner_radius).with_round_to_pixels(false)
}

pub(super) fn circle_place(center: Pos2, radius: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(2.0 * radius))
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::{TessellationOptions, Tessellator};
    use eframe::egui::{Mesh, pos2};

    use super::*;

    #[test]
    fn no_part_of_a_round_shadow_is_painted_twice() {
        for pixels_per_point in [1.25, 1.5, 1.75] {
            for pixel in 0..40_u8 {
                let center =
                    pos2(100.0 + f32::from(pixel), 300.0 + 2.0 * f32::from(pixel)) / pixels_per_point;
                let shape = shadow_shape(shadow(8, 18, Color32::BLACK), circle_place(center, 13.0), 13);
                assert!(!has_turned_triangle(&shape, pixels_per_point), "{center} at {pixels_per_point}");
            }
        }
    }

    /// Such a triangle lies on its neighbors.
    fn has_turned_triangle(shape: &RectShape, pixels_per_point: f32) -> bool {
        let mut mesh = Mesh::default();
        Tessellator::new(pixels_per_point, TessellationOptions::default(), [1, 1], Vec::new())
            .tessellate_rect(shape, &mut mesh);
        let (triangles, _) = mesh.indices.as_chunks();
        triangles.iter().any(|corners| {
            let [a, b, c] = corners.map(|corner| mesh.vertices[corner as usize].pos);
            let (first, second) = (b - a, c - a);
            first.x * second.y - first.y * second.x < -0.01
        })
    }
}
