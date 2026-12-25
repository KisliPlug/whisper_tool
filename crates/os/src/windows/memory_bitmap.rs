//! A picture in memory that both GDI and our own code can draw on.

use std::ffi::c_void;
use std::{io, ptr, slice};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
};

/// Rows run from top to bottom, four bytes per pixel in the order blue, green, red, unused.
pub struct MemoryBitmap {
    context: HDC,
    bitmap: HBITMAP,
    initial_bitmap: HGDIOBJ,
    pixels: *mut c_void,
    width: u32,
    height: u32,
}

impl MemoryBitmap {
    const BYTES_PER_PIXEL: usize = 4;

    /// A black picture.
    pub fn new(width: u32, height: u32) -> io::Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side(width)?,
                // A negative height puts the first row at the top.
                biHeight: -side(height)?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut pixels = ptr::null_mut();
        // SAFETY: `info` describes a picture without a palette. Everything that has been created is
        // released again when a later step fails.
        unsafe {
            let context = CreateCompatibleDC(ptr::null_mut());
            if context.is_null() {
                // Windows promises no error code for this call.
                return Err(io::Error::other("Windows refuses a device context (CreateCompatibleDC)"));
            }
            let bitmap = CreateDIBSection(context, &info, DIB_RGB_COLORS, &mut pixels, ptr::null_mut(), 0);
            if bitmap.is_null() {
                let error = io::Error::last_os_error();
                DeleteDC(context);
                return Err(error);
            }
            let initial_bitmap = SelectObject(context, bitmap);
            Ok(Self { context, bitmap, initial_bitmap, pixels, width, height })
        }
    }

    /// The device context to draw on, valid as long as this value.
    pub fn context(&self) -> HDC {
        self.context
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        // SAFETY: the memory has this size, lives as long as `self`, and GDI has finished drawing.
        unsafe {
            GdiFlush();
            slice::from_raw_parts(self.pixels.cast(), self.byte_count())
        }
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `pixels`; `&mut self` rules out a second reference.
        unsafe {
            GdiFlush();
            slice::from_raw_parts_mut(self.pixels.cast(), self.byte_count())
        }
    }

    fn byte_count(&self) -> usize {
        self.width as usize * self.height as usize * Self::BYTES_PER_PIXEL
    }
}

impl Drop for MemoryBitmap {
    fn drop(&mut self) {
        // SAFETY: the handles are ours. A bitmap can be deleted only after it has left its context.
        unsafe {
            SelectObject(self.context, self.initial_bitmap);
            DeleteObject(self.bitmap);
            DeleteDC(self.context);
        }
    }
}

fn side(length: u32) -> io::Result<i32> {
    i32::try_from(length).ok().filter(|length| *length > 0).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("picture side of {length} pixels"))
    })
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Graphics::Gdi::SetPixelV;

    use super::*;

    #[test]
    fn first_row_is_the_top_row_and_blue_comes_first() {
        let mut bitmap = MemoryBitmap::new(3, 2).unwrap();
        // SAFETY: the context is valid; the color is written as 0x00BBGGRR.
        unsafe { SetPixelV(bitmap.context(), 1, 0, 0x0011_2233) };
        assert_eq!(bitmap.pixels().len(), 24);
        assert_eq!(&bitmap.pixels()[4..7], [0x11, 0x22, 0x33]);
        bitmap.pixels_mut()[0] = 9;
        assert_eq!(bitmap.pixels()[0], 9);
    }

    #[test]
    fn empty_pictures_are_refused() {
        assert!(MemoryBitmap::new(0, 5).is_err());
        assert!(MemoryBitmap::new(5, u32::MAX).is_err());
    }
}
