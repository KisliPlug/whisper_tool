//! A recording as H.264 video, made by ffmpeg.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use tool_core::screen::ScreenError;
use tool_core::stop_switch::StopSwitch;
use tool_os::{error_text, screen_error};

use super::Recording;
use super::encoder_process::EncoderProcess;
use super::export::{RecordingExporter, check_stop};
use super::pacing::FrameRate;
use super::spool::SpooledFrames;

pub struct Mp4Exporter {
    ffmpeg: Option<PathBuf>,
}

impl Mp4Exporter {
    /// `None` when there is no ffmpeg on this computer. Every export fails then and says so.
    pub const fn new(ffmpeg: Option<PathBuf>) -> Self {
        Self { ffmpeg }
    }
}

impl RecordingExporter for Mp4Exporter {
    fn file_name(&self) -> &'static str {
        "recording.mp4"
    }

    fn label(&self) -> &'static str {
        "MP4"
    }

    fn export(&self, recording: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError> {
        let ffmpeg = self.ffmpeg.as_deref().ok_or_else(|| ScreenError::new("ffmpeg was not found"))?;
        let Recording { frames, rate, .. } = recording;
        let mut command = Command::new(ffmpeg);
        command.args(ffmpeg_arguments((frames.width(), frames.height()), *rate, target));
        let mut encoder = EncoderProcess::start(command, stop)
            .map_err(|error| ScreenError::new(format!("ffmpeg did not start: {}", error_text(&error))))?;
        let written = write_frames(frames, encoder.input(), stop);
        // When ffmpeg ends too early, writing fails, but only ffmpeg knows the reason.
        encoder.finish()?;
        written.map_err(|error| screen_error(&error))
    }
}

/// The pixel format stores colors for blocks of 2 x 2 pixels. An odd side loses its last pixels.
const fn even(side: u32) -> u32 {
    side - side % 2
}

/// What ffmpeg is told: raw frames from its standard input become the video `target`.
pub fn ffmpeg_arguments((width, height): (u32, u32), rate: FrameRate, target: &Path) -> Vec<OsString> {
    let size = format!("{}x{}", even(width), even(height));
    let rate = format!("{:.2}", rate.per_second());
    let input =
        ["-y", "-f", "rawvideo", "-vcodec", "rawvideo", "-s", &size, "-pix_fmt", "rgb24", "-r", &rate];
    let output = ["-i", "-", "-an", "-vcodec", "libx264", "-pix_fmt", "yuv420p", "-crf", "15", "-v", "error"];
    let mut arguments: Vec<OsString> = input.iter().chain(&output).map(OsString::from).collect();
    arguments.push(target.into());
    arguments
}

/// Writes all frames in the size that [`ffmpeg_arguments`] announces.
pub fn write_frames(
    frames: &mut SpooledFrames,
    output: &mut impl Write,
    stop: &StopSwitch,
) -> io::Result<()> {
    let row = frames.width() as usize * 3;
    let used_row = even(frames.width()) as usize * 3;
    let rows = even(frames.height()) as usize;
    let mut cropped = Vec::with_capacity(used_row * rows);
    for index in 0..frames.count() {
        check_stop(stop)?;
        cropped.clear();
        for line in frames.read(index)?.chunks_exact(row).take(rows) {
            cropped.extend_from_slice(&line[..used_row]);
        }
        output.write_all(&cropped)?;
    }
    Ok(())
}
