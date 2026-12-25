//! Pictures in the format PPM, which stores all pixels as they are. This is the fastest way from one program to
//! another, and image programs know it as well.

use std::io::{self, BufRead, Read, Write};

use tool_core::screen::RgbImage;

/// Lines of the header. The pixels begin right after them.
const HEADER_LINES: usize = 3;
/// More than any line of a header needs.
const LONGEST_LINE: u64 = 64;

pub(crate) fn write(picture: &RgbImage, mut output: impl Write) -> io::Result<()> {
    let header = format!("P6\n{} {}\n255\n", picture.width, picture.height);
    output.write_all(header.as_bytes())?;
    output.write_all(&picture.pixels)?;
    output.flush()
}

/// Reads exactly one picture, and nothing of what comes after it.
pub(crate) fn read(mut input: impl BufRead) -> io::Result<RgbImage> {
    let (width, height) = read_header(&mut input)?;
    let size = (width as usize).checked_mul(height as usize).and_then(|count| count.checked_mul(3));
    let size = size.ok_or_else(|| invalid("the picture is too large"))?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(size)?;
    input.take(size as u64).read_to_end(&mut pixels)?;
    if pixels.len() < size {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the picture is incomplete"));
    }
    Ok(RgbImage { width, height, pixels })
}

fn read_header(input: &mut impl BufRead) -> io::Result<(u32, u32)> {
    let mut header = String::new();
    for _ in 0..HEADER_LINES {
        if input.by_ref().take(LONGEST_LINE).read_line(&mut header)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "there is no picture"));
        }
    }
    let words: Vec<_> = header.split_ascii_whitespace().collect();
    let ["P6", width, height, "255"] = words[..] else {
        return Err(invalid("this is not a picture of the kind PPM with 255 levels"));
    };
    let number = |word: &str| word.parse().map_err(|_| invalid("the size of the picture is not a number"));
    Ok((number(width)?, number(height)?))
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> RgbImage {
        // Pixels can look like the end of a line.
        RgbImage { width: 5, height: 2, pixels: (0..30).collect() }
    }

    fn written(picture: &RgbImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        write(picture, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_picture_arrives_as_it_was() {
        let empty = RgbImage { width: 0, height: 0, pixels: Vec::new() };
        for picture in [picture(), empty] {
            assert_eq!(read(&written(&picture)[..]).unwrap(), picture);
        }
    }

    #[test]
    fn only_one_picture_is_read() {
        let mut bytes = written(&picture());
        bytes.extend(b"more");
        let mut input = &bytes[..];
        assert_eq!(read(&mut input).unwrap(), picture());
        assert_eq!(input, b"more");
    }

    #[test]
    fn a_picture_that_ends_too_early_is_an_error() {
        let bytes = written(&picture());
        for length in [0, 2, 5, bytes.len() - 1] {
            let error = read(&bytes[..length]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof, "{length} bytes: {error}");
        }
    }

    #[test]
    fn other_contents_are_refused() {
        let contents = [
            "P5\n1 1\n255\nabc",
            "P6\n1 1\n65535\nabcdef",
            "P6\n1 -1\n255\nabc",
            "P6\n4294967295 4294967295\n255\nabc",
            "a text without any end of the line, and it is longer than a line of the header can be, so that it goes on and on, and on again, until nobody wants to read it any more",
        ];
        for content in contents {
            let error = read(content.as_bytes()).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{content}: {error}");
        }
    }
}
