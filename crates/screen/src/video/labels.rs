//! Writes short texts into pictures.

use std::path::Path;
use std::sync::LazyLock;
use std::{env, fs};

use ab_glyph::{Font, FontRef, OutlinedGlyph, PxScale, point};
use tool_core::screen::RgbImage;

type Color = [u8; 3];

/// Left and top.
type Position = (u32, u32);

static FONT: LazyLock<LabelFont<'static>> = LazyLock::new(|| arial().unwrap_or_else(built_in));

/// The font of the labels.
pub fn label_font() -> &'static LabelFont<'static> {
    &FONT
}

/// Comes with Windows.
fn arial() -> Option<LabelFont<'static>> {
    let windows = env::var_os("SystemRoot")?;
    let file = Path::new(&windows).join("Fonts").join("arial.ttf");
    // The font is used until the program ends.
    LabelFont::new(fs::read(file).ok()?.leak())
}

fn built_in() -> LabelFont<'static> {
    LabelFont::new(include_bytes!("../../assets/Aileron-Regular.ttf")).expect("the built-in font can be read")
}

/// Writes white text with a black outline, which can be read on every background.
///
/// `at` is the corner of the line. The letters begin a little lower.
pub(super) fn write_label(picture: &mut RgbImage, text: &str, pixels_per_em: u32, at: Position) {
    const OUTLINE: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
    let line = FONT.line(text, pixels_per_em);
    let (left, top) = (at.0 as i32, at.1 as i32);
    for (x, y) in OUTLINE {
        line.draw(picture, (left + x, top + y), [0, 0, 0]);
    }
    line.draw(picture, (left, top), [255, 255, 255]);
}

/// Measures and places letters. Sizes are pixels per em, the usual meaning of a font size.
pub struct LabelFont<'data> {
    font: FontRef<'data>,
    units_per_em: f32,
}

impl<'data> LabelFont<'data> {
    /// `None` when the data is not a TrueType or OpenType font.
    pub fn new(data: &'data [u8]) -> Option<Self> {
        let font = FontRef::try_from_slice(data).ok()?;
        let units_per_em = font.units_per_em()?;
        Some(Self { font, units_per_em })
    }

    /// From the top of a line to the line on which the letters stand.
    pub fn ascent(&self, pixels_per_em: u32) -> f32 {
        self.pixels(self.font.ascent_unscaled(), pixels_per_em).ceil()
    }

    /// From there to the bottom of the line.
    pub fn descent(&self, pixels_per_em: u32) -> f32 {
        self.pixels(-self.font.descent_unscaled(), pixels_per_em).ceil()
    }

    /// The length of a text.
    pub fn advance(&self, text: &str, pixels_per_em: u32) -> f32 {
        text.chars().map(|letter| self.letter_advance(letter, pixels_per_em)).sum()
    }

    /// Each letter begins at a whole pixel, so that equal letters look equal.
    fn letter_advance(&self, letter: char, pixels_per_em: u32) -> f32 {
        self.pixels(self.font.h_advance_unscaled(self.font.glyph_id(letter)), pixels_per_em).round()
    }

    /// Rounded to 1/64 pixel, which is the step of all TrueType measures.
    fn pixels(&self, units: f32, pixels_per_em: u32) -> f32 {
        (units * pixels_per_em as f32 / self.units_per_em * 64.0).round() / 64.0
    }

    fn line(&self, text: &str, pixels_per_em: u32) -> Line {
        // The library scales by the height of a line and not by the em.
        let scale = PxScale::from(self.pixels(self.font.height_unscaled(), pixels_per_em));
        let baseline = self.ascent(pixels_per_em);
        let mut left = 0.0;
        let mut letters = Vec::new();
        for letter in text.chars() {
            let glyph = self.font.glyph_id(letter).with_scale_and_position(scale, point(left, baseline));
            // A space has no outline.
            letters.extend(self.font.outline_glyph(glyph));
            left += self.letter_advance(letter, pixels_per_em);
        }
        Line(letters)
    }
}

/// The outlines of a text whose line begins at (0, 0).
struct Line(Vec<OutlinedGlyph>);

impl Line {
    /// What does not fit in the picture is left out.
    fn draw(&self, picture: &mut RgbImage, (left, top): (i32, i32), color: Color) {
        for letter in &self.0 {
            let corner = letter.px_bounds().min;
            let (left, top) = (left + corner.x as i32, top + corner.y as i32);
            letter.draw(|x, y, coverage| blend(picture, (left + x as i32, top + y as i32), color, coverage));
        }
    }
}

/// `coverage` says which part of the pixel gets the new color, from 0 to 1.
fn blend(picture: &mut RgbImage, (x, y): (i32, i32), color: Color, coverage: f32) {
    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
        return;
    };
    if x >= picture.width || y >= picture.height {
        return;
    }
    let start = (y as usize * picture.width as usize + x as usize) * 3;
    // Rounding in the library can lift the coverage a little over 1.
    let coverage = coverage.clamp(0.0, 1.0);
    for (old, new) in picture.pixels[start..].iter_mut().zip(color) {
        *old = (f32::from(*old) + (f32::from(new) - f32::from(*old)) * coverage).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u32 = 14;

    fn gray_picture(width: u32, height: u32) -> RgbImage {
        RgbImage { width, height, pixels: vec![128; (width * height * 3) as usize] }
    }

    /// Left, top, right and bottom of everything that is no longer gray.
    fn changed_area(picture: &RgbImage) -> Option<(u32, u32, u32, u32)> {
        let changed = |&(x, y): &(u32, u32)| {
            let start = ((y * picture.width + x) * 3) as usize;
            picture.pixels[start..start + 3] != [128; 3]
        };
        let pixels = (0..picture.height).flat_map(|y| (0..picture.width).map(move |x| (x, y)));
        pixels.filter(changed).fold(None, |area, (x, y)| {
            let (left, top, right, bottom) = area.unwrap_or((x, y, x, y));
            Some((left.min(x), top.min(y), right.max(x), bottom.max(y)))
        })
    }

    #[test]
    fn a_label_stays_inside_its_line_and_outline() {
        let text = "12/12  t=59.93s";
        let mut picture = gray_picture(200, 40);
        write_label(&mut picture, text, SIZE, (6, 4));
        let (left, top, right, bottom) = changed_area(&picture).unwrap();
        let height = (FONT.ascent(SIZE) + FONT.descent(SIZE)) as u32;
        let width = FONT.advance(text, SIZE) as u32;
        assert!((5..=8).contains(&left), "left {left}");
        assert!((4..=9).contains(&top), "top {top}");
        // Rounding can move the last letter a little over the end of the line.
        assert!(right <= 7 + width && right > width - 6, "right {right}, width {width}");
        assert!(bottom <= 4 + height && bottom >= 4 + FONT.ascent(SIZE) as u32 - 1, "bottom {bottom}");
    }

    #[test]
    fn letters_are_white_with_a_black_outline() {
        let mut picture = gray_picture(200, 40);
        write_label(&mut picture, "12/12  t=59.93s", SIZE, (6, 4));
        let (pixels, _) = picture.pixels.as_chunks::<3>();
        assert!(pixels.iter().all(|[red, green, blue]| red == green && green == blue));
        assert!(pixels.iter().any(|[value, ..]| *value >= 250), "no letters");
        assert!(pixels.iter().any(|[value, ..]| *value <= 5), "no outline");
    }

    #[test]
    fn a_label_is_cut_at_the_edges_of_a_picture() {
        let mut picture = gray_picture(20, 9);
        write_label(&mut picture, "12/12  t=59.93s", SIZE, (0, 0));
        assert!(changed_area(&picture).is_some());
        write_label(&mut picture, "1", SIZE, (300, 300));
    }

    #[test]
    fn all_letters_of_the_labels_are_in_the_font() {
        for font in [label_font(), &built_in()] {
            let missing = font.font.glyph_id('\u{10FFFF}');
            for letter in "0123456789/.=ts ".chars() {
                assert_ne!(font.font.glyph_id(letter), missing, "{letter:?}");
            }
        }
    }
}
