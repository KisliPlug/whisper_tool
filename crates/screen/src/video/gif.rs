//! A recording as an endless GIF.

use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;

use gif::{DisposalMethod, Encoder, EncodingError, Frame, Repeat};
use tool_core::screen::ScreenError;
use tool_core::stop_switch::StopSwitch;
use tool_os::screen_error;

use super::Recording;
use super::export::{RecordingExporter, check_stop};
use super::pacing::FrameRate;
use super::palette::{IndexedPicture, Quantizer};
use super::spool::SpooledFrames;
use crate::store::write_new_file;

#[derive(Clone, Copy, Debug, Default)]
pub struct GifExporter;

impl RecordingExporter for GifExporter {
    fn file_name(&self) -> &'static str {
        "recording.gif"
    }

    fn label(&self) -> &'static str {
        "GIF"
    }

    fn export(&self, recording: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError> {
        let Recording { frames, rate, .. } = recording;
        write_new_file(target, |output| write_gif(frames, *rate, output, stop))
            .map_err(|error| screen_error(&error))
    }
}

/// How long the GIF shows one frame.
///
/// Players take less than 20 ms for a mistake and show the frame for 100 ms.
pub fn frame_milliseconds(rate: FrameRate) -> u32 {
    const SHORTEST: u32 = 20;
    ((1000.0 / rate.per_second()).round_ties_even() as u32).max(SHORTEST)
}

/// Frames that look the same become one frame that is shown for longer.
pub fn write_gif(
    frames: &mut SpooledFrames,
    rate: FrameRate,
    output: impl Write,
    stop: &StopSwitch,
) -> io::Result<()> {
    let frame_milliseconds = u64::from(frame_milliseconds(rate));
    let size = (frames.width(), frames.height());
    let mut quantizer = Quantizer::new();
    let mut shown = quantizer.reduce(frames.read(0)?);
    let mut milliseconds = frame_milliseconds;
    let mut writer = GifWriter::new(output, size, &shown)?;
    for index in 1..frames.count() {
        check_stop(stop)?;
        if !frames.repeats_previous(index) {
            let next = quantizer.reduce(frames.read(index)?);
            if !next.looks_like(&shown) {
                writer.write(&shown, milliseconds)?;
                shown = next;
                milliseconds = 0;
            }
        }
        milliseconds += frame_milliseconds;
    }
    writer.write(&shown, milliseconds)?;
    writer.finish()
}

struct GifWriter<W: Write> {
    encoder: Encoder<W>,
    width: u16,
    height: u16,
    has_frames: bool,
}

impl<W: Write> GifWriter<W> {
    /// The colors of the first picture become the common palette. Every other frame brings its own.
    fn new(output: W, (width, height): (u32, u32), first: &IndexedPicture) -> io::Result<Self> {
        let side = |side: u32| u16::try_from(side).map_err(|_| io::Error::other("too large for a GIF"));
        let (width, height) = (side(width)?, side(height)?);
        let mut encoder =
            Encoder::new(output, width, height, first.palette.as_flattened()).map_err(io_error)?;
        encoder.set_repeat(Repeat::Infinite).map_err(io_error)?;
        Ok(Self { encoder, width, height, has_frames: false })
    }

    /// The format counts in hundredths of a second and has 16 bits for that, which is about 11 minutes.
    /// A picture that is shown for longer is written several times.
    fn write(&mut self, picture: &IndexedPicture, milliseconds: u64) -> io::Result<()> {
        const LONGEST: u64 = u16::MAX as u64;
        let mut delay = milliseconds / 10;
        while delay > LONGEST {
            self.write_frame(picture, u16::MAX)?;
            delay -= LONGEST;
        }
        self.write_frame(picture, delay as u16)
    }

    fn write_frame(&mut self, picture: &IndexedPicture, delay: u16) -> io::Result<()> {
        let palette = self.has_frames.then(|| picture.palette.as_flattened().to_vec());
        self.has_frames = true;
        let frame = Frame {
            delay,
            dispose: DisposalMethod::Background,
            width: self.width,
            height: self.height,
            palette,
            buffer: Cow::Borrowed(&picture.pixels),
            ..Frame::default()
        };
        self.encoder.write_frame(&frame).map_err(io_error)
    }

    fn finish(self) -> io::Result<()> {
        self.encoder.into_inner().map_err(io_error)?.flush()
    }
}

/// Keeps the number of a system error for the message.
fn io_error(error: EncodingError) -> io::Error {
    match error {
        EncodingError::Io(error) => error,
        other => io::Error::other(other),
    }
}
