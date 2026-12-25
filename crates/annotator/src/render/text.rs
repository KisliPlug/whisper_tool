//! Texts on the picture.
//!
//! The lines are broken at the size of the picture only, and then drawn like that at every zoom. Rounding would
//! otherwise put a word at the edge of its box on one line in the window and on the next in the saved picture.

use std::ops::Range;
use std::sync::Arc;

use epaint::emath::{Align, GuiRounding as _};
use epaint::text::{
    FontDefinitions, FontProvider, Fonts, FontsView, Glyph, LayoutJob, TextFormat, TextOptions, ViewportKey,
};
use epaint::{Color32, ColorImage, FontColorTransferFunction, FontId, Galley, Vec2};
use tiny_skia::PixmapMut;
use unicode_segmentation::UnicodeSegmentation as _;

use super::View;
use crate::color::StrokeColor;
use crate::geometry::Area;
use crate::item::{Style, TextBox};

/// From one line to the next, in text sizes.
const LINE_HEIGHT: f64 = 1.25;
/// A narrower box breaks its text as if it were this wide.
pub const NARROWEST_BOX: f64 = 20.0;
const PICTURE_SIZE: f32 = 1.0;

/// How a text of this style looks when a picture pixel is `scale` points large.
pub fn text_format(style: Style, scale: f64) -> TextFormat {
    let size = f64::from(style.font_size) * scale;
    let [red, green, blue] = style.color.rgb();
    TextFormat {
        font_id: FontId::proportional(size as f32),
        line_height: Some((size * LINE_HEIGHT) as f32),
        // Otherwise letters move down by what is added to round the height of their line.
        valign: Align::TOP,
        color: Color32::from_rgb(red, green, blue),
        ..TextFormat::default()
    }
}

/// A text with the places where its box breaks it into lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenText {
    text: String,
    lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    bytes: Range<usize>,
    /// Whether the user broke the line here. Otherwise the box was full.
    ends_with_newline: bool,
}

impl BrokenText {
    fn new(text: &str, room: f32, mut width_of: impl FnMut(&str) -> f32) -> Self {
        let mut lines = Vec::new();
        let mut start = 0;
        for paragraph in text.split('\n') {
            let mut breaker = LineBreaker { room, lines: Vec::new(), start: 0, used: 0.0 };
            breaker.add(paragraph, &mut width_of);
            lines.extend(breaker.lines.into_iter().map(|bytes| Line {
                ends_with_newline: bytes.end == paragraph.len() && start + bytes.end < text.len(),
                bytes: start + bytes.start..start + bytes.end,
            }));
            start += paragraph.len() + 1;
        }
        Self { text: text.to_owned(), lines }
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|line| &self.text[line.bytes.clone()])
    }

    fn lay_out(&self, fonts: &mut FontsView<'_>, format: &TextFormat, pixels_per_point: f32) -> Galley {
        let lines: Vec<Arc<Galley>> = self
            .lines()
            .map(|line| fonts.layout_job(LayoutJob::single_section(line.to_owned(), format.clone())))
            .collect();
        let whole = LayoutJob::single_section(self.text.clone(), format.clone());
        let mut galley = Galley::concat(Arc::new(whole), &lines, pixels_per_point);
        let line_height = format.line_height.unwrap_or_default();
        for (index, (row, line)) in galley.rows.iter_mut().zip(&self.lines).enumerate() {
            // The top of a line is rounded once. Adding up rounded heights would drift away with every line.
            row.pos.y = (index as f32 * line_height).round_to_pixels(pixels_per_point);
            row.ends_with_newline = line.ends_with_newline;
        }
        galley
    }
}

/// Puts one word after the other into lines of a box with this room.
struct LineBreaker {
    room: f32,
    lines: Vec<Range<usize>>,
    /// Where the current line starts, and how much of it is used.
    start: usize,
    used: f32,
}

impl LineBreaker {
    /// The last line ends with the paragraph.
    fn add(&mut self, paragraph: &str, mut width_of: impl FnMut(&str) -> f32) {
        const BLANKS: [char; 2] = [' ', '\t'];
        let mut start = 0;
        for (end, _) in unicode_linebreak::linebreaks(paragraph) {
            let word = paragraph[start..end].trim_end_matches(BLANKS);
            let width = width_of(word);
            self.make_room(start, width);
            if width <= self.room {
                self.used += width;
            } else {
                for (place, letter) in word.grapheme_indices(true) {
                    let width = width_of(letter);
                    self.make_room(start + place, width);
                    self.used += width;
                }
            }
            // Blanks never start a line. Those at its end may stand beyond the edge of the box.
            self.used += width_of(&paragraph[start + word.len()..end]);
            start = end;
        }
        self.lines.push(self.start..paragraph.len());
    }

    /// Ends the line at this place when it has no room for something of this width.
    fn make_room(&mut self, place: usize, width: f32) {
        // More blanks can follow those that already stand beyond the edge.
        let has_room = width == 0.0 || self.used + width <= self.room;
        if place > self.start && !has_room {
            self.lines.push(self.start..place);
            (self.start, self.used) = (place, 0.0);
        }
    }
}

pub struct TextPainter {
    fonts: Fonts,
}

impl TextPainter {
    /// `fallbacks` are asked for characters that the `definitions` do not have.
    pub fn new(definitions: FontDefinitions, fallbacks: Vec<Arc<dyn FontProvider>>) -> Self {
        Self { fonts: Fonts::new(options(), definitions).with_font_providers(fallbacks) }
    }

    /// Gives up what the last pictures did not need any more. Call it before each new picture.
    pub fn forget_unused(&mut self) {
        self.fonts.begin_pass(options(), ViewportKey::default());
    }

    /// Breaks lines like the saved picture does: between words if possible, inside of words that are wider than
    /// the box.
    pub fn break_lines(&mut self, text: &TextBox, style: Style) -> BrokenText {
        let room = text.area.width.max(NARROWEST_BOX) as f32;
        let format = text_format(style, 1.0);
        let mut fonts = self.fonts.with_pixels_per_point(PICTURE_SIZE);
        BrokenText::new(&text.text, room, |part| {
            let part = fonts.layout_job(LayoutJob::single_section(part.to_owned(), format.clone()));
            part.rows.iter().flat_map(|row| &row.glyphs).map(|glyph| glyph.advance_width).sum()
        })
    }

    /// Positions of all characters, in points, with the origin in the top left corner of the box. The lines
    /// break where they do in the saved picture, whatever the size in `format` is.
    pub fn lay_out(
        &mut self,
        text: &TextBox,
        style: Style,
        format: &TextFormat,
        pixels_per_point: f32,
    ) -> Galley {
        let lines = self.break_lines(text, style);
        lines.lay_out(&mut self.fonts.with_pixels_per_point(pixels_per_point), format, pixels_per_point)
    }

    pub(super) fn draw(&mut self, text: &TextBox, style: Style, view: View, target: &mut PixmapMut<'_>) {
        let scale = view.scale as f32;
        let galley = self.lay_out(text, style, &text_format(style, 1.0), scale);

        let corner = view.to_buffer(text.area.top_left());
        let corner = Vec2::new(corner.x as f32, corner.y as f32).round();
        let mut pen = GlyphPen { atlas: self.fonts.texture_atlas().image(), color: style.color, target };
        for row in &galley.rows {
            for glyph in row.glyphs.iter().filter(|glyph| !glyph.uv_rect.is_nothing()) {
                let position = row.pos.to_vec2() + glyph.pos.to_vec2() + glyph.uv_rect.offset;
                pen.draw(glyph, corner + (position * scale).round());
            }
        }
    }

    pub(super) fn covered_area(&mut self, text: &TextBox, style: Style) -> Area {
        let size = self.lay_out(text, style, &text_format(style, 1.0), PICTURE_SIZE).size();
        let written = Area { width: f64::from(size.x), height: f64::from(size.y), ..text.area };
        let both = Area::enclosing([text.area, written].into_iter()).expect("there are two areas");
        // Letters may reach beyond their line and to the left of their place.
        both.grown(f64::from(style.font_size))
    }
}

fn options() -> TextOptions {
    TextOptions {
        // Room for about 200 of the largest letters at the largest zoom. When the room is used up, letters
        // replace each other.
        max_texture_side: 4096,
        // The text gets the coverage of the font as it is. The library would make it heavier for dark windows.
        color_transfer_function: FontColorTransferFunction::Off,
        ..TextOptions::default()
    }
}

/// Copies letters out of the texture of the fonts.
struct GlyphPen<'atlas, 'target, 'pixels> {
    atlas: &'atlas ColorImage,
    color: StrokeColor,
    target: &'target mut PixmapMut<'pixels>,
}

impl GlyphPen<'_, '_, '_> {
    /// `corner` is the pixel for the top left corner of the glyph. It may lie outside of the target.
    fn draw(&mut self, glyph: &Glyph, corner: Vec2) {
        let [left, top] = glyph.uv_rect.min.map(usize::from);
        let [right, bottom] = glyph.uv_rect.max.map(usize::from);
        for v in top..bottom {
            for u in left..right {
                let texel = self.atlas[(u, v)];
                let color = if glyph.is_color { texel } else { tinted(texel, self.color) };
                self.blend(corner.x as i64 + (u - left) as i64, corner.y as i64 + (v - top) as i64, color);
            }
        }
    }

    fn blend(&mut self, x: i64, y: i64, color: Color32) {
        let (width, height) = (i64::from(self.target.width()), i64::from(self.target.height()));
        if color.a() == 0 || !(0..width).contains(&x) || !(0..height).contains(&y) {
            return;
        }
        let start = ((y * width + x) * 4) as usize;
        let pixel = &mut self.target.data_mut()[start..start + 4];
        for (below, above) in pixel.iter_mut().zip(color.to_array()) {
            *below = above + multiplied(*below, u8::MAX - color.a());
        }
    }
}

fn tinted(texel: Color32, color: StrokeColor) -> Color32 {
    let [red, green, blue] = color.rgb();
    Color32::from_rgba_premultiplied(
        multiplied(texel.r(), red),
        multiplied(texel.g(), green),
        multiplied(texel.b(), blue),
        texel.a(),
    )
}

/// Both factors stand for numbers from 0 to 1.
fn multiplied(a: u8, b: u8) -> u8 {
    let product = u16::from(a) * u16::from(b);
    ((product + 127) / 255) as u8
}
