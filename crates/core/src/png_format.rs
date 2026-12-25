//! Pictures in the PNG format.

use std::io::{self, BufRead, Seek, Write};

pub use png::Compression;
use png::{BitDepth, ColorType, Decoder, DecodingError, Encoder, EncodingError, Transformations};

use crate::screen::RgbImage;

pub fn write(picture: &RgbImage, compression: Compression, output: impl Write) -> io::Result<()> {
    encode(picture, compression, output).map_err(|error| match error {
        // The conversion of the library would lose the number of the system error.
        EncodingError::IoError(error) => error,
        other => other.into(),
    })
}

fn encode(picture: &RgbImage, compression: Compression, output: impl Write) -> Result<(), EncodingError> {
    let mut encoder = Encoder::new(output, picture.width, picture.height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&picture.pixels)?;
    writer.finish()
}

/// Reads every kind of PNG. Transparency is ignored: a transparent pixel keeps its color.
pub fn read(input: impl BufRead + Seek) -> io::Result<RgbImage> {
    let mut decoder = Decoder::new(input);
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader.output_buffer_size().ok_or(DecodingError::LimitsExceeded)?;
    let mut samples = vec![0; size];
    let frame = reader.next_frame(&mut samples)?;
    samples.truncate(frame.buffer_size());
    let pixels = rgb_pixels(frame.color_type, samples);
    Ok(RgbImage { width: frame.width, height: frame.height, pixels })
}

fn rgb_pixels(color_type: ColorType, samples: Vec<u8>) -> Vec<u8> {
    match color_type {
        // The decoder has replaced the indexes by their colors.
        ColorType::Rgb | ColorType::Indexed => samples,
        ColorType::Rgba => {
            let (pixels, _) = samples.as_chunks::<4>();
            pixels.iter().flat_map(|&[red, green, blue, _]| [red, green, blue]).collect()
        }
        ColorType::Grayscale => samples.iter().flat_map(|&level| [level; 3]).collect(),
        ColorType::GrayscaleAlpha => {
            let (pixels, _) = samples.as_chunks::<2>();
            pixels.iter().flat_map(|&[level, _]| [level; 3]).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    struct FullDisk;

    impl Write for FullDisk {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from_raw_os_error(112))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn written(picture: &RgbImage) -> Vec<u8> {
        let mut file = Vec::new();
        write(picture, Compression::Fast, &mut file).unwrap();
        file
    }

    /// The pixels of a file with two pixels next to each other.
    fn pixels_of(color_type: ColorType, depth: BitDepth, samples: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, 2, 1);
        encoder.set_color(color_type);
        encoder.set_depth(depth);
        if color_type == ColorType::Indexed {
            encoder.set_palette(vec![1, 2, 3, 4, 5, 6]);
        }
        encoder.write_header().unwrap().write_image_data(samples).unwrap();
        let picture = read(Cursor::new(file)).unwrap();
        assert_eq!((picture.width, picture.height), (2, 1));
        picture.pixels
    }

    #[test]
    fn a_picture_survives_the_way_through_a_file() {
        let picture = RgbImage { width: 5, height: 3, pixels: (0..45).collect() };
        assert_eq!(read(Cursor::new(written(&picture))).unwrap(), picture);
    }

    #[test]
    fn every_kind_of_png_becomes_rgb() {
        let eight = BitDepth::Eight;
        assert_eq!(pixels_of(ColorType::Rgba, eight, &[1, 2, 3, 0, 4, 5, 6, 255]), [1, 2, 3, 4, 5, 6]);
        assert_eq!(pixels_of(ColorType::Grayscale, eight, &[7, 8]), [7, 7, 7, 8, 8, 8]);
        assert_eq!(pixels_of(ColorType::GrayscaleAlpha, eight, &[7, 0, 8, 255]), [7, 7, 7, 8, 8, 8]);
        assert_eq!(pixels_of(ColorType::Indexed, eight, &[1, 0]), [4, 5, 6, 1, 2, 3]);
        let sixteen = [1, 99, 2, 99, 3, 99, 4, 99, 5, 99, 6, 99];
        assert_eq!(pixels_of(ColorType::Rgb, BitDepth::Sixteen, &sixteen), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn errors_of_the_disk_keep_their_number() {
        let picture = RgbImage { width: 1, height: 1, pixels: vec![0; 3] };
        let error = write(&picture, Compression::Fast, FullDisk).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(112));
    }

    #[test]
    fn a_cut_off_file_is_an_error() {
        let file = written(&RgbImage { width: 9, height: 9, pixels: vec![5; 243] });
        assert!(read(Cursor::new(&file[..file.len() / 2])).is_err());
    }
}
