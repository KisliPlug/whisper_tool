//! The line of text that tells the user how a picker works.

use tool_core::screen::Rect;
use tool_os::windows::{MemoryBitmap, wide};
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject,
    FW_BOLD, GetTextExtentPoint32W, HFONT, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT, TextOutW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

use crate::geometry::{PicturePart, visible_part};

/// Distance of the text from the left and the upper edge.
const INDENT: i32 = 20;
/// Smoothed letters can reach a little beyond the measured size.
const MARGIN: i32 = 2;

/// Writes a line in white on a picture. Returns the part that it covers, unless the picture is too
/// small to show anything of it.
pub(crate) fn draw_hint(picture: &MemoryBitmap, text: &str) -> Option<PicturePart> {
    let context = picture.context();
    let text: Vec<u16> = text.encode_utf16().collect();
    let length = text.len() as i32;
    let font = bold_font();
    let mut size = SIZE::default();
    // SAFETY: the context, the text and `size` are valid during the calls, and the font is deleted only
    // after it has left the context. A failed call leaves the line out or shows it in another font. The
    // picker works without it, so that this is not worth an error.
    unsafe {
        let previous_font = SelectObject(context, font);
        SetBkMode(context, TRANSPARENT as i32);
        SetTextColor(context, 0x00ff_ffff);
        GetTextExtentPoint32W(context, text.as_ptr(), length, &mut size);
        TextOutW(context, INDENT, INDENT, text.as_ptr(), length);
        SelectObject(context, previous_font);
        DeleteObject(font);
    }
    let covered = Rect {
        x: INDENT - MARGIN,
        y: INDENT - MARGIN,
        width: (size.cx + 2 * MARGIN) as u32,
        height: (size.cy + 2 * MARGIN) as u32,
    };
    visible_part(Rect { x: 0, y: 0, width: picture.width(), height: picture.height() }, covered)
}

/// Segoe UI in 14 points at the scaling of the main monitor.
fn bold_font() -> HFONT {
    const POINTS: i32 = 14;
    const POINTS_PER_INCH: i32 = 72;
    // SAFETY: the call has no conditions.
    let pixels_per_inch = unsafe { GetDpiForSystem() } as i32;
    let height = (POINTS * pixels_per_inch + POINTS_PER_INCH / 2) / POINTS_PER_INCH;
    let name = wide("Segoe UI");
    // SAFETY: the name ends with zero and lives until the call returns.
    unsafe {
        CreateFontW(
            // Negative: the height of the letters, without the space between two lines.
            -height,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(CLEARTYPE_QUALITY),
            u32::from(DEFAULT_PITCH),
            name.as_ptr(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::{fill, rows};

    #[test]
    fn text_is_white_and_stays_in_its_part() {
        let mut picture = MemoryBitmap::new(600, 80).unwrap();
        let covered = draw_hint(&picture, "Some words — and a dash").unwrap();
        assert_eq!((covered.left, covered.top), (18, 18));
        let is_white = |pixel: &[u8; 4]| pixel[..3] == [0xff; 3];
        let mut rows = rows(covered, 600);
        assert!(rows.any(|row| picture.pixels()[row].as_chunks::<4>().0.iter().any(is_white)));
        fill(picture.pixels_mut(), 600, covered, [0; 4]);
        assert!(picture.pixels().as_chunks::<4>().0.iter().all(|pixel| pixel[..3] == [0; 3]));
    }

    #[test]
    fn tiny_picture_has_no_room_for_it() {
        let picture = MemoryBitmap::new(10, 10).unwrap();
        assert_eq!(draw_hint(&picture, "Some words"), None);
    }
}
