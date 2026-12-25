//! Pictures as PNG files.

use std::io;
use std::path::Path;

use tool_core::png_format::{self, Compression};
use tool_core::screen::RgbImage;

use crate::store::write_new_file;

/// Writes the pictures of screenshots.
pub trait PictureFiles: Send + Sync {
    /// Creates the file. Fails with [`io::ErrorKind::AlreadyExists`] when there is one, and leaves nothing
    /// behind when it fails for another reason.
    fn create(&self, path: &Path, picture: &RgbImage) -> io::Result<()>;
}

/// Writes real files. The user waits for them, so speed matters more than size.
#[derive(Clone, Copy, Debug, Default)]
pub struct PngFiles;

impl PictureFiles for PngFiles {
    fn create(&self, path: &Path, picture: &RgbImage) -> io::Result<()> {
        write_new_file(path, |output| png_format::write(picture, Compression::Fast, output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_with_missing_pixels_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        let picture = RgbImage { width: 2, height: 2, pixels: vec![0; 3] };
        assert!(PngFiles.create(&path, &picture).is_err());
        assert!(!path.exists());
    }
}
