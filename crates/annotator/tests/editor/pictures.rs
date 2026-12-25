//! What drawing tests need.

use tool_annotator::render::{Renderer, TextPainter};
use tool_annotator::window::fonts::FontSet;

pub(crate) fn renderer() -> Renderer {
    let fonts = FontSet::load();
    Renderer::new(TextPainter::new(fonts.definitions, fonts.fallbacks))
}
