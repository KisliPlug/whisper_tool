//! The dot whose color shows the state of the program.

use std::{io, ptr};

use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, HICON};

use crate::color::Color;

/// Coordinates and lengths are in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Circle {
    /// The same distance from the left and from the upper edge.
    pub center: f64,
    pub radius: f64,
}

impl Circle {
    fn for_icon(size: usize) -> Self {
        let size = size as f64;
        Self { center: size / 2.0, radius: size * 6.0 / 16.0 }
    }

    /// The share of a pixel that lies inside, from 0 to 255.
    pub fn coverage(&self, column: usize, row: usize) -> u8 {
        const SAMPLES: usize = 8;
        let distance =
            |pixel: usize, sample: usize| pixel as f64 + (sample as f64 + 0.5) / SAMPLES as f64 - self.center;
        let is_inside = |sample: &usize| {
            let x = distance(column, sample % SAMPLES);
            let y = distance(row, sample / SAMPLES);
            x * x + y * y <= self.radius * self.radius
        };
        let inside = (0..SAMPLES * SAMPLES).filter(is_inside).count();
        (inside * 255 / (SAMPLES * SAMPLES)) as u8
    }
}

/// Blue, green, red and opacity of every pixel, row by row from the top.
pub fn dot_pixels(size: usize, color: Color) -> Vec<u8> {
    let circle = Circle::for_icon(size);
    let [blue, green, red] = color.blue_green_red();
    let pixel = |index| [blue, green, red, circle.coverage(index % size, index / size)];
    (0..size * size).flat_map(pixel).collect()
}

pub(crate) struct DotIcon(HICON);

impl DotIcon {
    pub(crate) fn new(size: i32, color: Color) -> io::Result<Self> {
        let side = usize::try_from(size).map_err(io::Error::other)?;
        let pixels = dot_pixels(side, color);
        // One bit per pixel, in rows of whole 16-bit words. Zero leaves the decision to the opacity.
        let mask = vec![0_u8; side.div_ceil(16) * 2 * side];
        // SAFETY: both pictures have the length that belongs to this size and to one and 32 bits per pixel.
        let icon = unsafe { CreateIcon(ptr::null_mut(), size, size, 1, 32, mask.as_ptr(), pixels.as_ptr()) };
        if icon.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(icon)) }
    }

    pub(crate) fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for DotIcon {
    fn drop(&mut self) {
        // SAFETY: the icon is ours. The taskbar keeps a copy.
        unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use tool_os::windows::MemoryBitmap;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};

    use super::*;

    const RED: Color = Color(0xe7_4c_3c);

    #[test]
    fn the_dot_is_symmetric() {
        for size in [16, 20, 24, 32] {
            let opacity: Vec<_> = dot_pixels(size, RED).chunks(4).map(|pixel| pixel[3]).collect();
            let rows: Vec<_> = opacity.chunks(size).collect();
            assert!(rows.iter().eq(rows.iter().rev()), "{size}");
            assert!(opacity.iter().eq(opacity.iter().rev()), "{size}");
            assert_eq!((rows[0][0], rows[size / 2][size / 2]), (0, 255), "{size}");
        }
    }

    /// Windows must neither draw the corners nor darken the rim.
    #[test]
    fn windows_blends_the_rim_with_the_background() {
        const SIZE: usize = 24;
        const BACKGROUND: u8 = 200;
        let mut picture = MemoryBitmap::new(SIZE as u32, SIZE as u32).unwrap();
        picture.pixels_mut().fill(BACKGROUND);
        let icon = DotIcon::new(SIZE as i32, RED).unwrap();
        let (context, size) = (picture.context(), SIZE as i32);
        // SAFETY: icon and context are valid, and no brush is needed.
        let drawn =
            unsafe { DrawIconEx(context, 0, 0, icon.handle(), size, size, 0, ptr::null_mut(), DI_NORMAL) };
        assert_ne!(drawn, 0);
        for (seen, wanted) in picture.pixels().chunks(4).zip(dot_pixels(SIZE, RED).chunks(4)) {
            let opacity = f64::from(wanted[3]) / 255.0;
            for (seen, wanted) in seen.iter().zip(wanted).take(3) {
                let blended = f64::from(*wanted) * opacity + f64::from(BACKGROUND) * (1.0 - opacity);
                assert!((f64::from(*seen) - blended).abs() <= 2.0, "{seen} instead of {blended}");
            }
        }
    }
}
