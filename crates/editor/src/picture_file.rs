//! Pictures as files, for the way back from the editor.

use std::fs::File;
use std::io::{self, BufReader, BufWriter};
use std::path::Path;

use tool_core::png_format::{self, Compression};
use tool_core::screen::RgbImage;

pub(crate) fn write_picture(path: &Path, picture: &RgbImage) -> io::Result<()> {
    let output = BufWriter::new(File::create(path)?);
    // The user waits, and the file is read only once.
    png_format::write(picture, Compression::Fast, output)
}

pub(crate) fn read_picture(path: &Path) -> io::Result<RgbImage> {
    png_format::read(BufReader::new(File::open(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_the_way_through_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        let picture = RgbImage { width: 5, height: 3, pixels: (0..45).collect() };
        write_picture(&path, &picture).unwrap();
        assert_eq!(read_picture(&path).unwrap(), picture);
    }

    #[test]
    fn errors_of_the_system_keep_their_number() {
        let folder = tempfile::tempdir().unwrap();
        let picture = RgbImage { width: 1, height: 1, pixels: vec![0; 3] };
        let error = write_picture(&folder.path().join("missing").join("a.png"), &picture).unwrap_err();
        assert!(error.raw_os_error().is_some(), "{error}");
    }
}
