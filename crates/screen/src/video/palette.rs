//! Finds the up to 256 colors of a GIF frame.

use std::collections::HashMap;
use std::ops::Range;

type Color = [u8; 3];

const MAX_COLORS: usize = 256;

/// A picture whose pixels are positions in a list of colors.
pub(super) struct IndexedPicture {
    pub(super) palette: Vec<Color>,
    pub(super) pixels: Vec<u8>,
}

impl IndexedPicture {
    /// Whether both show the same, even when their palettes are in a different order.
    pub(super) fn looks_like(&self, other: &Self) -> bool {
        let color = |picture: &Self, index: u8| picture.palette[usize::from(index)];
        self.pixels.len() == other.pixels.len()
            && self.pixels.iter().zip(&other.pixels).all(|(&a, &b)| color(self, a) == color(other, b))
    }
}

/// A picture with few colors keeps them exactly.
fn keep_colors(colors: &[Color]) -> Option<IndexedPicture> {
    let mut palette = Vec::new();
    let mut known = HashMap::new();
    let mut pixels = Vec::with_capacity(colors.len());
    // Most pixels look like their neighbor. Finding the runs is much faster than asking the map each time.
    for run in colors.chunk_by(|left, right| left == right) {
        let color = run[0];
        let index = match known.get(&color) {
            Some(&index) => index,
            None => {
                let index = u8::try_from(palette.len()).ok()?;
                palette.push(color);
                known.insert(color, index);
                index
            }
        };
        pixels.resize(pixels.len() + run.len(), index);
    }
    Some(IndexedPicture { palette, pixels })
}

/// Bits of each channel that decide which cell of the color cube a color belongs to.
const CELL_BITS: u32 = 6;
const CELLS_PER_SIDE: usize = 1 << CELL_BITS;
const CELL_COUNT: usize = CELLS_PER_SIDE.pow(3);

/// All pixels whose colors are nearly the same.
#[derive(Clone, Copy, Default)]
struct Cell {
    pixels: u64,
    sums: [u64; 3],
}

fn cell_of(color: Color) -> usize {
    color.iter().fold(0, |cell, &value| (cell << CELL_BITS) | usize::from(value >> (8 - CELL_BITS)))
}

/// Position of a cell along red, green or blue.
fn coordinate(cell: usize, channel: usize) -> usize {
    (cell >> (CELL_BITS as usize * (2 - channel))) & (CELLS_PER_SIDE - 1)
}

/// Neighboring cells that share one color of the palette, as a range of the list of used cells.
struct ColorBox {
    cells: Range<usize>,
    pixels: u64,
    /// The channel in which the box is the longest, and the coordinates of both ends.
    channel: usize,
    first: usize,
    last: usize,
}

impl ColorBox {
    /// The benefit of splitting it: many pixels that are far apart. A single cell cannot be split.
    const fn weight(&self) -> u64 {
        self.pixels * (self.last - self.first) as u64
    }
}

/// Reduces pictures to 256 colors. The tables are large, so they are used for all frames.
pub(super) struct Quantizer {
    cells: Vec<Cell>,
    used: Vec<usize>,
    palette_index: Vec<u8>,
}

impl Quantizer {
    pub(super) fn new() -> Self {
        Self {
            cells: vec![Cell::default(); CELL_COUNT],
            used: Vec::new(),
            palette_index: vec![0; CELL_COUNT],
        }
    }

    /// `rgb` has three bytes per pixel.
    pub(super) fn reduce(&mut self, rgb: &[u8]) -> IndexedPicture {
        let (colors, _) = rgb.as_chunks::<3>();
        keep_colors(colors).unwrap_or_else(|| self.approximate(colors))
    }

    /// Median cut: the color cube is split again and again, so that each part holds about as many pixels.
    fn approximate(&mut self, colors: &[Color]) -> IndexedPicture {
        self.count(colors);
        let boxes = self.split_colors();
        let mut palette = Vec::with_capacity(boxes.len());
        for (index, color_box) in boxes.iter().enumerate() {
            palette.push(self.average(color_box));
            for &cell in &self.used[color_box.cells.clone()] {
                self.palette_index[cell] = index as u8;
            }
        }
        let pixels = colors.iter().map(|&color| self.palette_index[cell_of(color)]).collect();
        IndexedPicture { palette, pixels }
    }

    fn count(&mut self, colors: &[Color]) {
        for cell in self.used.drain(..) {
            self.cells[cell] = Cell::default();
        }
        for &color in colors {
            let index = cell_of(color);
            let cell = &mut self.cells[index];
            if cell.pixels == 0 {
                self.used.push(index);
            }
            cell.pixels += 1;
            for (sum, value) in cell.sums.iter_mut().zip(color) {
                *sum += u64::from(value);
            }
        }
    }

    fn split_colors(&mut self) -> Vec<ColorBox> {
        let mut boxes = vec![self.color_box(0..self.used.len())];
        while boxes.len() < MAX_COLORS {
            let heaviest = boxes.iter().enumerate().max_by_key(|(_, color_box)| color_box.weight());
            let Some((position, _)) = heaviest.filter(|(_, color_box)| color_box.weight() > 0) else {
                break;
            };
            let color_box = boxes.swap_remove(position);
            let middle = self.split(&color_box);
            boxes.push(self.color_box(color_box.cells.start..middle));
            boxes.push(self.color_box(middle..color_box.cells.end));
        }
        boxes
    }

    fn color_box(&self, cells: Range<usize>) -> ColorBox {
        let used = &self.used[cells.clone()];
        let side = |channel: usize| {
            let ends = used.iter().map(|&cell| coordinate(cell, channel));
            let (first, last) = ends.fold((CELLS_PER_SIDE, 0), |(first, last), coordinate| {
                (first.min(coordinate), last.max(coordinate))
            });
            (channel, first, last)
        };
        let longest = [side(1), side(2)].into_iter().fold(side(0), |longest, side| {
            if side.2 - side.1 > longest.2 - longest.1 { side } else { longest }
        });
        let (channel, first, last) = longest;
        ColorBox {
            pixels: used.iter().map(|&cell| self.cells[cell].pixels).sum(),
            cells,
            channel,
            first,
            last,
        }
    }

    /// Orders the cells of a box into two halves with about as many pixels, and returns where the second
    /// one begins. Neither of them is empty.
    fn split(&mut self, color_box: &ColorBox) -> usize {
        let used = &mut self.used[color_box.cells.clone()];
        let mut pixels_at = [0; CELLS_PER_SIDE];
        for &cell in &*used {
            pixels_at[coordinate(cell, color_box.channel)] += self.cells[cell].pixels;
        }
        let mut plane = color_box.first;
        let mut below = pixels_at[plane];
        while below < color_box.pixels / 2 && plane + 1 < color_box.last {
            plane += 1;
            below += pixels_at[plane];
        }
        let is_above = |cell: &usize| coordinate(*cell, color_box.channel) > plane;
        used.sort_unstable_by_key(is_above);
        color_box.cells.start + used.partition_point(|cell| !is_above(cell))
    }

    fn average(&self, color_box: &ColorBox) -> Color {
        let mut sums = [0; 3];
        for &cell in &self.used[color_box.cells.clone()] {
            for (sum, part) in sums.iter_mut().zip(self.cells[cell].sums) {
                *sum += part;
            }
        }
        sums.map(|sum| ((sum + color_box.pixels / 2) / color_box.pixels) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors_of(picture: &IndexedPicture) -> Vec<Color> {
        picture.pixels.iter().map(|&index| picture.palette[usize::from(index)]).collect()
    }

    /// Red goes from left to right and green from top to bottom. Nearly every pixel has its own color.
    fn gradient(width: usize, height: usize) -> Vec<Color> {
        let scaled = |position: usize, length: usize| (position * 255 / (length - 1)) as u8;
        let color = |(x, y)| [scaled(x, width), scaled(y, height), 128];
        (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(color).collect()
    }

    fn mean_error(colors: &[Color], picture: &IndexedPicture) -> f64 {
        let shown = colors_of(picture);
        let error: u64 = colors
            .as_flattened()
            .iter()
            .zip(shown.as_flattened())
            .map(|(&wanted, &shown)| u64::from(wanted.abs_diff(shown)))
            .sum();
        error as f64 / (colors.len() * 3) as f64
    }

    #[test]
    fn up_to_256_colors_stay_exact() {
        for count in [1, 2, 255, 256] {
            let colors: Vec<Color> = (0..1000).map(|i| [(i % count) as u8, 7, 200]).collect();
            let picture = Quantizer::new().reduce(colors.as_flattened());
            assert_eq!(picture.palette.len(), count);
            assert_eq!(colors_of(&picture), colors);
        }
    }

    #[test]
    fn more_colors_become_similar_ones() {
        let colors = gradient(300, 200);
        let picture = Quantizer::new().reduce(colors.as_flattened());
        assert_eq!(picture.palette.len(), MAX_COLORS);
        let error = mean_error(&colors, &picture);
        assert!(error < 4.0, "mean error {error}");
    }

    /// A window with a plain background and a photo in it: the background must not change its color.
    #[test]
    fn a_plain_background_keeps_its_color() {
        let background = [30, 30, 46];
        let mut colors = vec![background; 200_000];
        colors.extend(gradient(100, 100));
        let picture = Quantizer::new().reduce(colors.as_flattened());
        assert_eq!(colors_of(&picture)[0], background);
    }

    #[test]
    fn a_quantizer_forgets_the_previous_picture() {
        let mut quantizer = Quantizer::new();
        quantizer.reduce(vec![[250, 250, 250]; 1000].as_flattened());
        quantizer.reduce(gradient(90, 90).as_flattened());
        let colors = gradient(64, 80);
        let again = quantizer.reduce(colors.as_flattened());
        let first = Quantizer::new().reduce(colors.as_flattened());
        assert_eq!(colors_of(&again), colors_of(&first));
    }

    /// 257 colors in few cells: there are fewer boxes than colors, and every pixel still has a color.
    #[test]
    fn colors_that_are_all_close_together_need_no_full_palette() {
        let colors: Vec<Color> = (0..257_u16).map(|i| [i as u8 / 32, i as u8 % 32, (i >> 8) as u8]).collect();
        let picture = Quantizer::new().reduce(colors.as_flattened());
        assert!(picture.palette.len() < 32, "{}", picture.palette.len());
        assert!(mean_error(&colors, &picture) < 2.0);
    }

    #[test]
    fn pictures_are_compared_by_their_colors() {
        let picture = |palette: &[Color], pixels: &[u8]| IndexedPicture {
            palette: palette.to_vec(),
            pixels: pixels.to_vec(),
        };
        let (red, blue) = ([255, 0, 0], [0, 0, 255]);
        let first = picture(&[red, blue], &[0, 1, 1]);
        assert!(first.looks_like(&picture(&[blue, red], &[1, 0, 0])));
        assert!(!first.looks_like(&picture(&[blue, red], &[0, 1, 1])));
        assert!(!first.looks_like(&picture(&[red, blue], &[0, 1])));
    }
}
