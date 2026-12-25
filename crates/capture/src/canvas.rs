//! What the window of a picker shows: a dark background, a hint, and the outline of the region.

use std::rc::Rc;
use std::{io, mem};

use tool_core::screen::Rect;
use tool_os::windows::MemoryBitmap;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{BitBlt, HDC, SRCCOPY};

use crate::geometry::{PicturePart, Point, sides_of_outline, visible_part};
use crate::hint::draw_hint;
use crate::pixels::{dim, fill, rows};

const GRAY: [u8; 4] = [0x26, 0x26, 0x26, 0];
const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0];
const RED: [u8; 4] = [0x33, 0x00, 0xff, 0];

/// A red line on a wider white one can be seen on every picture.
const WHITE_PEN: u32 = 9;
const RED_PEN: u32 = 4;

pub(crate) enum Background {
    /// A picture of the screen, which is shown darker.
    Frozen(Rc<MemoryBitmap>),
    /// One color. The window is translucent, so that the live screen can be seen behind it.
    Plain,
}

impl Background {
    fn hint(&self) -> &'static str {
        match self {
            Self::Frozen(_) => "Frozen screen — click two corner points (Esc to cancel)",
            Self::Plain => "Click two corner points (Esc to cancel)",
        }
    }
}

/// Holds the complete picture of the window. While the outline follows the mouse only the parts under
/// its lines are drawn again, because the desktop can have ten million pixels.
pub(crate) struct Canvas {
    area: Rect,
    background: Background,
    picture: MemoryBitmap,
    /// The parts under the hint or the outline.
    covered: Vec<PicturePart>,
}

impl Canvas {
    /// `area` is the part of the desktop that the window covers. The picture of a frozen screen has the
    /// same size.
    pub(crate) fn new(area: Rect, background: Background) -> io::Result<Self> {
        let picture = MemoryBitmap::new(area.width, area.height)?;
        let mut canvas = Self { area, background, picture, covered: Vec::new() };
        canvas.uncover(PicturePart { left: 0, top: 0, width: area.width, height: area.height });
        canvas.covered.extend(draw_hint(&canvas.picture, canvas.background.hint()));
        Ok(canvas)
    }

    /// Replaces the hint or the outline before it. Returns the parts that look different now.
    pub(crate) fn draw_outline(&mut self, first: Point, second: Point) -> Vec<PicturePart> {
        let mut changed = mem::take(&mut self.covered);
        for part in &changed {
            self.uncover(*part);
        }
        let (white, red) =
            (self.visible_sides(first, second, WHITE_PEN), self.visible_sides(first, second, RED_PEN));
        for (parts, color) in [(&white, WHITE), (&red, RED)] {
            for part in parts {
                fill(self.picture.pixels_mut(), self.area.width, *part, color);
            }
        }
        changed.extend(&white);
        self.covered = white;
        changed
    }

    /// Copies a part of the picture to the same place of the window.
    pub(crate) fn show(&self, window: HDC, part: RECT) {
        let (width, height) = (part.right - part.left, part.bottom - part.top);
        let picture = self.picture.context();
        // SAFETY: both contexts are open during the call.
        unsafe { BitBlt(window, part.left, part.top, width, height, picture, part.left, part.top, SRCCOPY) };
    }

    fn visible_sides(&self, first: Point, second: Point, pen: u32) -> Vec<PicturePart> {
        let sides = sides_of_outline(first, second, pen);
        sides.into_iter().filter_map(|side| visible_part(self.area, side)).collect()
    }

    fn uncover(&mut self, part: PicturePart) {
        let width = self.area.width;
        match &self.background {
            Background::Plain => fill(self.picture.pixels_mut(), width, part, GRAY),
            Background::Frozen(screen) => {
                let (source, target) = (screen.pixels(), self.picture.pixels_mut());
                for row in rows(part, width) {
                    for (target, source) in target[row.clone()].iter_mut().zip(&source[row]) {
                        *target = dim(*source);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: -100, y: -50, width: 700, height: 300 };

    fn pixels(canvas: &Canvas) -> &[[u8; 4]] {
        canvas.picture.pixels().as_chunks().0
    }

    /// The color at a position of the window.
    fn pixel(canvas: &Canvas, x: usize, y: usize) -> [u8; 4] {
        pixels(canvas)[y * AREA.width as usize + x]
    }

    fn frozen_screen() -> Rc<MemoryBitmap> {
        let mut screen = MemoryBitmap::new(AREA.width, AREA.height).unwrap();
        for (index, value) in screen.pixels_mut().iter_mut().enumerate() {
            *value = (index % 251) as u8;
        }
        Rc::new(screen)
    }

    fn is_inside(part: &PicturePart, x: u32, y: u32) -> bool {
        (part.left..part.left + part.width).contains(&x) && (part.top..part.top + part.height).contains(&y)
    }

    #[test]
    fn hint_disappears_with_the_first_corner() {
        let mut canvas = Canvas::new(AREA, Background::Plain).unwrap();
        let is_plain = |canvas: &Canvas| pixels(canvas).iter().all(|pixel| *pixel == GRAY);
        assert!(!is_plain(&canvas));
        let elsewhere = Point { x: 5000, y: 5000 };
        let changed = canvas.draw_outline(elsewhere, elsewhere);
        assert_eq!(changed.len(), 1);
        assert!(is_plain(&canvas));
    }

    #[test]
    fn frozen_screen_is_shown_darker() {
        let screen = frozen_screen();
        let mut canvas = Canvas::new(AREA, Background::Frozen(screen.clone())).unwrap();
        let elsewhere = Point { x: 5000, y: 5000 };
        canvas.draw_outline(elsewhere, elsewhere);
        let expected: Vec<u8> = screen.pixels().iter().map(|value| dim(*value)).collect();
        assert!(canvas.picture.pixels() == expected);
    }

    #[test]
    fn outline_is_red_between_white() {
        let mut canvas = Canvas::new(AREA, Background::Plain).unwrap();
        // The corners are at (200, 100) and (400, 200) of the window.
        canvas.draw_outline(Point { x: 300, y: 150 }, Point { x: 100, y: 50 });
        let across_the_left_side: Vec<_> = (195..206).map(|x| pixel(&canvas, x, 150)).collect();
        let expected = [GRAY, WHITE, WHITE, RED, RED, RED, RED, WHITE, WHITE, WHITE, GRAY];
        assert_eq!(across_the_left_side, expected);
        assert_eq!(pixel(&canvas, 300, 100), RED);
        assert_eq!(pixel(&canvas, 300, 200), RED);
        assert_eq!(pixel(&canvas, 400, 150), RED);
        assert_eq!(pixel(&canvas, 300, 150), GRAY);
    }

    #[test]
    fn moving_the_outline_leaves_nothing_behind() {
        let screen = frozen_screen();
        let first = Point { x: -90, y: 100 };
        let mut moved = Canvas::new(AREA, Background::Frozen(screen.clone())).unwrap();
        for second in [first, Point { x: 700, y: 400 }, Point { x: 50, y: -60 }] {
            moved.draw_outline(first, second);
        }
        let mut direct = Canvas::new(AREA, Background::Frozen(screen)).unwrap();
        direct.draw_outline(first, Point { x: 50, y: -60 });
        assert!(moved.picture.pixels() == direct.picture.pixels());
    }

    #[test]
    fn all_changes_are_reported() {
        let mut canvas = Canvas::new(AREA, Background::Frozen(frozen_screen())).unwrap();
        let first = Point { x: 0, y: 0 };
        for second in [first, Point { x: 300, y: 120 }, Point { x: -80, y: 200 }] {
            let before = pixels(&canvas).to_vec();
            let changed = canvas.draw_outline(first, second);
            let pairs = before.iter().zip(pixels(&canvas));
            for (index, _) in pairs.enumerate().filter(|(_, (before, after))| before != after) {
                let (x, y) = (index as u32 % AREA.width, index as u32 / AREA.width);
                assert!(changed.iter().any(|part| is_inside(part, x, y)), "{x}, {y}");
            }
        }
    }

    #[test]
    fn window_receives_the_requested_part() {
        let mut canvas = Canvas::new(AREA, Background::Plain).unwrap();
        canvas.draw_outline(Point { x: 100, y: 50 }, Point { x: 300, y: 150 });
        let window = MemoryBitmap::new(AREA.width, AREA.height).unwrap();
        canvas.show(window.context(), RECT { left: 190, top: 90, right: 210, bottom: 110 });
        let row = &window.pixels().as_chunks::<4>().0[100 * AREA.width as usize..];
        assert_eq!(row[200], RED);
        assert_eq!(row[210], [0; 4]);
    }
}
