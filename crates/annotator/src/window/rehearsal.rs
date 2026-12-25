//! The first drawing takes much longer than all others, because the graphics driver and the fonts get ready only
//! then. A rehearsal that nobody sees takes this time while the user is still busy with something else.

use std::mem;
use std::sync::Arc;

use eframe::egui::{Context, Pos2, RawInput, Rect, vec2};
use eframe::egui_glow::Painter;
use eframe::glow;
use tool_core::screen::RgbImage;

use super::EditorWindow;
use super::fonts::FontSet;

const WINDOW: [u32; 2] = [1500, 1000];

/// Draws a whole window where the real one is drawn next. The window is still hidden then.
pub(super) fn rehearse(gl: &Arc<glow::Context>, fonts: &FontSet) {
    // Without a rehearsal the window only opens later.
    let Ok(mut painter) = Painter::new(Arc::clone(gl), "", None, true) else { return };
    let context = Context::default();
    let mut editor = EditorWindow::new(&context, fonts, gray_picture(), Box::new(|_| Ok(())));
    let size = vec2(WINDOW[0] as f32, WINDOW[1] as f32);
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..RawInput::default() };
    let mut output = context.run_ui(input, |ui| editor.show(ui));
    let shapes = context.tessellate(mem::take(&mut output.shapes), output.pixels_per_point);
    painter.paint_and_update_textures(WINDOW, 1.0, &shapes, &mut output.textures_delta);
    // The answer comes only when everything has been drawn.
    painter.read_screen_rgba([1, 1]);
    painter.destroy();
}

fn gray_picture() -> RgbImage {
    let [width, height] = WINDOW;
    RgbImage { width, height, pixels: vec![128; (width * height * 3) as usize] }
}
