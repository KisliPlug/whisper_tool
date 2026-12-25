//! The icon of the program in the title bar and in the taskbar: a pen on a green sheet.

use eframe::egui::{Color32, IconData};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use super::icons::Icon;
use super::theme::{ACCENT_FILL, WHITE};

const SIDE: u32 = 64;
/// Of the corners of the sheet.
const RADIUS: f32 = 14.0;
/// Of the pen, in pixels per unit of its own sheet.
const PEN_SCALE: f32 = 1.75;

pub(super) fn app_icon() -> IconData {
    let mut pixels = Pixmap::new(SIDE, SIDE).expect("the size is not zero");
    let side = SIDE as f32;
    paint_sheet(&mut pixels);
    let pen = Icon::Pen.path_for_drawing().expect("the icon has lines");
    let stroke =
        Stroke { width: 2.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    let corner = (side - Icon::SHEET * PEN_SCALE) / 2.0;
    let place = Transform::from_row(PEN_SCALE, 0.0, 0.0, PEN_SCALE, corner, corner);
    pixels.stroke_path(&pen, &paint(WHITE), &stroke, place, None);
    IconData { rgba: pixels.take_demultiplied(), width: SIDE, height: SIDE }
}

fn paint_sheet(pixels: &mut Pixmap) {
    let (near, far) = (RADIUS, SIDE as f32 - RADIUS);
    let mut sheet = PathBuilder::new();
    for (x, y) in [(near, near), (far, near), (near, far), (far, far)] {
        sheet.push_circle(x, y, RADIUS);
    }
    let bar = |x, y, width, height| Rect::from_xywh(x, y, width, height).expect("the size is not zero");
    sheet.push_rect(bar(near, 0.0, far - near, SIDE as f32));
    sheet.push_rect(bar(0.0, near, SIDE as f32, far - near));
    let sheet = sheet.finish().expect("the sheet has an outline");
    pixels.fill_path(&sheet, &paint(ACCENT_FILL), FillRule::Winding, Transform::identity(), None);
}

fn paint(color: Color32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(color.r(), color.g(), color.b(), u8::MAX));
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_shows_a_pen_on_a_sheet_with_round_corners() {
        let icon = app_icon();
        let pixel = |x: u32, y: u32| {
            let start = ((y * icon.width + x) * 4) as usize;
            [icon.rgba[start], icon.rgba[start + 1], icon.rgba[start + 2], icon.rgba[start + 3]]
        };
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(32, 2), ACCENT_FILL.to_array());
        assert!((0..SIDE).any(|x| pixel(x, 32) == WHITE.to_array()));
    }
}
