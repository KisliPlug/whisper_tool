//! The fonts of the popup and the recording indicator at one resolution.

use std::io;

use tool_os::windows::{MemoryBitmap, wide};
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::{
    CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DEFAULT_QUALITY, DeleteObject,
    GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, OUT_DEFAULT_PRECIS, SelectObject, TEXTMETRICW,
};

use super::appearance::FontRole;
use super::layout::{LineMetrics, TextMeasure};

pub struct Fonts {
    /// In the order of `FontRole::ALL`.
    fonts: Vec<Font>,
    /// Windows measures text only with a device context at hand.
    ruler: MemoryBitmap,
}

impl Fonts {
    pub fn new(dots_per_inch: i32) -> io::Result<Self> {
        let fonts =
            FontRole::ALL.iter().map(|role| Font::new(*role, dots_per_inch)).collect::<Result<_, _>>()?;
        Ok(Self { fonts, ruler: MemoryBitmap::new(1, 1)? })
    }

    /// Runs `work` while texts on `picture` appear in the font of `role`.
    pub(super) fn with_font<T>(
        &self,
        picture: &MemoryBitmap,
        role: FontRole,
        work: impl FnOnce(HDC) -> T,
    ) -> T {
        let context = picture.context();
        // SAFETY: the context and the font exist until the end of this function, and by then the
        // context has let go of the font.
        let former = unsafe { SelectObject(context, self.fonts[role as usize].0) };
        let result = work(context);
        // SAFETY: as above.
        unsafe { SelectObject(context, former) };
        result
    }
}

impl TextMeasure for Fonts {
    fn line_metrics(&self, role: FontRole) -> LineMetrics {
        let mut metrics = TEXTMETRICW::default();
        self.with_font(&self.ruler, role, |context| {
            // SAFETY: the context is valid and `metrics` is ours.
            unsafe { GetTextMetricsW(context, &mut metrics) }
        });
        LineMetrics { ascent: metrics.tmAscent, descent: metrics.tmDescent }
    }

    fn width(&self, role: FontRole, text: &str) -> i32 {
        let units = utf16(text);
        let mut size = SIZE::default();
        self.with_font(&self.ruler, role, |context| {
            // SAFETY: the context is valid, pointer and length describe `units`, and `size` is ours.
            unsafe { GetTextExtentPoint32W(context, units.as_ptr(), units.len() as i32, &mut size) }
        });
        size.cx
    }
}

/// A text as Windows measures and draws it: the end of an extremely long line is left out.
pub(super) fn utf16(text: &str) -> Vec<u16> {
    const LONGEST_LINE_OF_GDI: usize = 8192;
    text.encode_utf16().take(LONGEST_LINE_OF_GDI).collect()
}

struct Font(HFONT);

impl Font {
    fn new(role: FontRole, dots_per_inch: i32) -> io::Result<Self> {
        let spec = role.spec();
        let face = wide(spec.face);
        // A negative height means the size of the characters without the space above them.
        let height = -spec.pixels(dots_per_inch);
        // SAFETY: the name ends with zero and lives until the call returns.
        let font = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                spec.weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                DEFAULT_QUALITY.into(),
                DEFAULT_PITCH.into(),
                face.as_ptr(),
            )
        };
        if font.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(font)) }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: the font is ours, and `with_font` leaves it selected nowhere.
        unsafe { DeleteObject(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_finds_its_own_font() {
        for (index, role) in FontRole::ALL.into_iter().enumerate() {
            assert_eq!(role as usize, index);
        }
        let fonts = Fonts::new(96).unwrap();
        // The columns of Consolas are equally wide, those of Segoe UI are not.
        let same_width = |role| fonts.width(role, "iiii") == fonts.width(role, "WWWW");
        assert!(same_width(FontRole::PopupSubject));
        assert!(!same_width(FontRole::PopupText));
    }

    #[test]
    fn extremely_long_lines_still_have_a_width() {
        let fonts = Fonts::new(96).unwrap();
        let width = |length| fonts.width(FontRole::PopupText, &"x".repeat(length));
        assert!(width(100) > 0);
        assert_eq!(width(100_000), width(8192));
        assert_eq!(width(0), 0);
    }
}
