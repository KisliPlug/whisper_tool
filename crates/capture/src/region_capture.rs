//! Reads one region of the screen again and again.

use tool_core::screen::{Rect, RegionCapture, RegionGrabber, ScreenError};
use tool_os::screen_error;
use tool_os::windows::MemoryBitmap;

use crate::desktop::copy_screen;
use crate::pixels::rgb_from_gdi;

pub(crate) struct ScreenCapture;

impl RegionCapture for ScreenCapture {
    fn open(&self, region: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError> {
        let picture = MemoryBitmap::new(region.width, region.height).map_err(|error| screen_error(&error))?;
        Ok(Box::new(ScreenGrabber { region, picture }))
    }
}

/// Uses the same memory for every picture.
struct ScreenGrabber {
    region: Rect,
    picture: MemoryBitmap,
}

impl RegionGrabber for ScreenGrabber {
    fn grab(&mut self, rgb: &mut [u8]) -> Result<(), ScreenError> {
        let expected = self.region.width as usize * self.region.height as usize * 3;
        if rgb.len() != expected {
            return Err(ScreenError::new(format!("{} bytes for a picture of {expected}", rgb.len())));
        }
        copy_screen(self.region.x, self.region.y, &self.picture).map_err(|error| screen_error(&error))?;
        rgb_from_gdi(self.picture.pixels(), rgb);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_regions_are_refused() {
        assert!(ScreenCapture.open(Rect { x: 0, y: 0, width: 0, height: 10 }).is_err());
    }

    #[test]
    fn buffer_of_another_size_is_refused_before_the_screen_is_read() {
        let mut grabber = ScreenCapture.open(Rect { x: 0, y: 0, width: 5, height: 5 }).unwrap();
        let error = grabber.grab(&mut [0; 10]).unwrap_err();
        assert_eq!(error.to_string(), "10 bytes for a picture of 75");
    }
}
