//! The frames of a recording in a temporary file.
//!
//! One minute of raw frames takes gigabytes. Compressed, and with equal frames stored once, it is a small
//! part of that, and only a few frames are in memory at any time.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};

use zstd::bulk::{Compressor, Decompressor};

/// The fastest one: the frames have to be stored faster than they arrive.
const COMPRESSION_LEVEL: i32 = 1;

pub trait SpoolFile: Read + Write + Seek + Send {}

impl<File: Read + Write + Seek + Send> SpoolFile for File {}

/// Where a frame is in the file.
#[derive(Clone, Copy)]
struct StoredFrame {
    offset: u64,
    length: u32,
    repeats_previous: bool,
}

#[derive(Clone, Copy)]
struct FrameSize {
    width: u32,
    height: u32,
}

impl FrameSize {
    const fn bytes(self) -> usize {
        self.width as usize * self.height as usize * 3
    }
}

pub struct SpoolWriter {
    size: FrameSize,
    file: Box<dyn SpoolFile>,
    end: u64,
    frames: Vec<StoredFrame>,
    previous: Vec<u8>,
    compressor: Compressor<'static>,
    compressed: Vec<u8>,
}

impl SpoolWriter {
    pub fn new(width: u32, height: u32, file: Box<dyn SpoolFile>) -> io::Result<Self> {
        let size = FrameSize { width, height };
        Ok(Self {
            size,
            file,
            end: 0,
            frames: Vec::new(),
            previous: vec![0; size.bytes()],
            compressor: Compressor::new(COMPRESSION_LEVEL)?,
            compressed: Vec::with_capacity(zstd::compress_bound(size.bytes())),
        })
    }

    /// Stores a frame and returns a buffer of the same size that can be filled again.
    ///
    /// After an error nothing more can be stored, but the frames before it are safe.
    pub fn append(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        if let Some(&last) = self.frames.last()
            && frame == self.previous
        {
            self.frames.push(StoredFrame { repeats_previous: true, ..last });
            return Ok(frame);
        }
        self.compressor.compress_to_buffer(&frame, &mut self.compressed)?;
        let length = u32::try_from(self.compressed.len()).map_err(io::Error::other)?;
        self.file.write_all(&self.compressed)?;
        self.frames.push(StoredFrame { offset: self.end, length, repeats_previous: false });
        self.end += u64::from(length);
        Ok(std::mem::replace(&mut self.previous, frame))
    }

    /// Ends the writing, so that the frames can be read.
    pub fn finish(self) -> io::Result<SpooledFrames> {
        Ok(SpooledFrames {
            size: self.size,
            file: self.file,
            frames: self.frames,
            decompressor: Decompressor::new()?,
            compressed: self.compressed,
            pixels: self.previous,
            offset_of_pixels: None,
        })
    }
}

/// The frames of a finished recording, in the layout of `RgbImage`.
pub struct SpooledFrames {
    size: FrameSize,
    file: Box<dyn SpoolFile>,
    frames: Vec<StoredFrame>,
    decompressor: Decompressor<'static>,
    compressed: Vec<u8>,
    /// The frame that was read last.
    pixels: Vec<u8>,
    offset_of_pixels: Option<u64>,
}

impl SpooledFrames {
    pub const fn count(&self) -> usize {
        self.frames.len()
    }

    pub const fn width(&self) -> u32 {
        self.size.width
    }

    pub const fn height(&self) -> u32 {
        self.size.height
    }

    /// Whether the frame looks exactly like the one before it.
    pub fn repeats_previous(&self, index: usize) -> bool {
        self.frames.get(index).is_some_and(|frame| frame.repeats_previous)
    }

    /// The pixels of one frame. Reading the same picture again costs nothing.
    pub fn read(&mut self, index: usize) -> io::Result<&[u8]> {
        let Some(&frame) = self.frames.get(index) else {
            return Err(io::Error::new(ErrorKind::InvalidInput, format!("there is no frame {index}")));
        };
        if self.offset_of_pixels != Some(frame.offset) {
            // An error leaves the buffer half filled, so it must not count as this frame.
            self.offset_of_pixels = None;
            self.load(frame)?;
            self.offset_of_pixels = Some(frame.offset);
        }
        Ok(&self.pixels)
    }

    fn load(&mut self, frame: StoredFrame) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(frame.offset))?;
        self.compressed.resize(frame.length as usize, 0);
        self.file.read_exact(&mut self.compressed)?;
        let length = self.decompressor.decompress_to_buffer(&self.compressed, self.pixels.as_mut_slice())?;
        if length == self.size.bytes() {
            Ok(())
        } else {
            Err(io::Error::new(ErrorKind::InvalidData, "a stored frame is damaged"))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use tool_fixtures::noise;

    use super::*;

    /// Takes a number of bytes and is full then.
    struct SmallDisk {
        file: Cursor<Vec<u8>>,
        space: usize,
    }

    impl Write for SmallDisk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.space == 0 {
                return Err(io::Error::from(ErrorKind::StorageFull));
            }
            let written = self.file.write(&bytes[..bytes.len().min(self.space)])?;
            self.space -= written;
            Ok(written)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for SmallDisk {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.file.read(buffer)
        }
    }

    impl Seek for SmallDisk {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.file.seek(position)
        }
    }

    #[test]
    fn frames_come_back_in_any_order() {
        let frames: Vec<_> = (0..4).map(|seed| noise(seed, 20 * 10 * 3)).collect();
        let mut writer = SpoolWriter::new(20, 10, Box::new(Cursor::new(Vec::new()))).unwrap();
        for frame in &frames {
            assert_eq!(writer.append(frame.clone()).unwrap().len(), frame.len());
        }
        let mut stored = writer.finish().unwrap();
        assert_eq!((stored.width(), stored.height(), stored.count()), (20, 10, 4));
        for index in [0, 1, 2, 3, 3, 0, 2] {
            assert_eq!(stored.read(index).unwrap(), frames[index], "frame {index}");
        }
        assert_eq!(stored.read(4).unwrap_err().kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn equal_frames_take_no_space() {
        let still = noise(1, 20 * 10 * 3);
        let other = noise(2, 20 * 10 * 3);
        let mut writer = SpoolWriter::new(20, 10, Box::new(Cursor::new(Vec::new()))).unwrap();
        writer.append(still.clone()).unwrap();
        let size_of_one = writer.end;
        for _ in 0..100 {
            writer.append(still.clone()).unwrap();
        }
        assert_eq!(writer.end, size_of_one);
        writer.append(other.clone()).unwrap();
        writer.append(still.clone()).unwrap();
        let mut stored = writer.finish().unwrap();
        assert_eq!(stored.count(), 103);
        let repeated: Vec<_> = (0..103).filter(|&index| stored.repeats_previous(index)).collect();
        assert_eq!(repeated, (1..=100).collect::<Vec<_>>());
        assert_eq!(stored.read(101).unwrap(), other);
        assert_eq!(stored.read(102).unwrap(), still);
    }

    /// The buffer for the comparison begins black, so a black first frame must not count as a repetition.
    #[test]
    fn a_black_first_frame_is_stored() {
        let mut writer = SpoolWriter::new(4, 4, Box::new(Cursor::new(Vec::new()))).unwrap();
        writer.append(vec![0; 48]).unwrap();
        let mut stored = writer.finish().unwrap();
        assert!(!stored.repeats_previous(0));
        assert_eq!(stored.read(0).unwrap(), [0_u8; 48]);
    }

    #[test]
    fn frames_before_a_full_disk_are_safe() {
        let frames: Vec<_> = (0..3).map(|seed| noise(seed, 20 * 10 * 3)).collect();
        let disk = SmallDisk { file: Cursor::new(Vec::new()), space: 1500 };
        let mut writer = SpoolWriter::new(20, 10, Box::new(disk)).unwrap();
        writer.append(frames[0].clone()).unwrap();
        writer.append(frames[1].clone()).unwrap();
        assert_eq!(writer.append(frames[2].clone()).unwrap_err().kind(), ErrorKind::StorageFull);
        let mut stored = writer.finish().unwrap();
        assert_eq!(stored.count(), 2);
        assert_eq!(stored.read(1).unwrap(), frames[1]);
        assert_eq!(stored.read(0).unwrap(), frames[0]);
    }
}
