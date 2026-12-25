//! Opens the window. All that takes long happens before the screenshot is there.

use eframe::CreationContext;

use super::fonts::FontSet;
use super::{Deliver, EditorWindow, options, rehearsal};
use crate::arrival::Arrival;

/// Shows the screenshot until the user saves or closes the window. `deliver` is not called without saving.
pub fn run(screenshot: Arrival, deliver: Deliver<'_>) -> Result<(), String> {
    let create = move |creation: &CreationContext<'_>| {
        let window = creation.winit_window();
        if let Some(window) = window {
            options::color_title(window);
        }
        let fonts = FontSet::load();
        if let Some(gl) = &creation.gl
            && !screenshot.is_complete()
        {
            rehearsal::rehearse(gl, &fonts);
        }
        let screenshot = screenshot.wait()?;
        if let Some(window) = window {
            options::place(window, (screenshot.width, screenshot.height));
        }
        let editor = EditorWindow::new(&creation.egui_ctx, &fonts, screenshot, deliver);
        options::follow_mouse_settings(&creation.egui_ctx);
        Ok(Box::new(editor) as Box<dyn eframe::App>)
    };
    eframe::run_native(options::TITLE, options::native(), Box::new(create)).map_err(|error| error.to_string())
}
