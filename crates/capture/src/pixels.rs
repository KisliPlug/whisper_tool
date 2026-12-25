//! Pixels as GDI stores them: four bytes in the order blue, green, red, unused.

use std::ops::Range;

use tool_core::screen::RgbImage;

use crate::geometry::PicturePart;

const BYTES_PER_PIXEL: usize = 4;

/// Darkens one byte of a pixel, for the picture behind a selection.
pub fn dim(value: u8) -> u8 {
    ((u32::from(value) * 160) >> 8) as u8
}

/// Converts pixels to the layout of [`RgbImage`]. Both slices hold the same number of pixels.
pub fn rgb_from_gdi(pixels: &[u8], rgb: &mut [u8]) {
    let targets = rgb.as_chunks_mut::<3>().0;
    for ([blue, green, red, _], target) in pixels.as_chunks::<BYTES_PER_PIXEL>().0.iter().zip(targets) {
        *target = [*red, *green, *blue];
    }
}

/// Cuts a part out of a picture that is `picture_width` pixels wide.
pub fn cut_out(pixels: &[u8], picture_width: u32, part: PicturePart) -> RgbImage {
    let bytes_per_row = part.width as usize * 3;
    let mut rgb = vec![0; bytes_per_row * part.height as usize];
    for (row, target) in rows(part, picture_width).zip(rgb.chunks_exact_mut(bytes_per_row)) {
        rgb_from_gdi(&pixels[row], target);
    }
    RgbImage { width: part.width, height: part.height, pixels: rgb }
}

/// Fills a part of a picture with one color.
pub fn fill(pixels: &mut [u8], picture_width: u32, part: PicturePart, color: [u8; BYTES_PER_PIXEL]) {
    for row in rows(part, picture_width) {
        pixels[row].as_chunks_mut::<BYTES_PER_PIXEL>().0.fill(color);
    }
}

/// Where the rows of a part are in the bytes of a picture that is `picture_width` pixels wide.
pub fn rows(part: PicturePart, picture_width: u32) -> impl Iterator<Item = Range<usize>> {
    let length = part.width as usize * BYTES_PER_PIXEL;
    (part.top..part.top + part.height).map(move |row| {
        let first_pixel = row as usize * picture_width as usize + part.left as usize;
        let start = first_pixel * BYTES_PER_PIXEL;
        start..start + length
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 x 3 pixels. Blue is the column, green the row and red the number of the pixel.
    fn picture() -> Vec<u8> {
        (0..9).flat_map(|pixel| [pixel % 3, pixel / 3, pixel, 0xee]).collect()
    }

    #[test]
    fn part_keeps_its_rows_and_loses_the_unused_byte() {
        let part = PicturePart { left: 1, top: 1, width: 2, height: 2 };
        let image = cut_out(&picture(), 3, part);
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(image.pixels, [4, 1, 1, 5, 1, 2, 7, 2, 1, 8, 2, 2]);
    }

    #[test]
    fn fill_changes_nothing_around_the_part() {
        let mut pixels = picture();
        fill(&mut pixels, 3, PicturePart { left: 0, top: 1, width: 2, height: 1 }, [9; 4]);
        let mut expected = picture();
        expected[12..20].fill(9);
        assert_eq!(pixels, expected);
    }
}
