//! Recordings of a region of the screen, from the first frame to the finished files.

pub mod encoder_process;
pub mod export;
pub mod gif;
pub mod grid;
pub mod labels;
pub mod lanczos;
pub mod limited_file;
pub mod mp4;
pub mod pacing;
mod palette;
mod priority;
pub mod recorder;
pub mod spool;

use tool_core::screen::{Rect, ScreenError};

use pacing::FrameRate;
use spool::SpooledFrames;

pub(crate) use priority::lower_thread_priority;

/// A recording that has ended and can be exported.
pub struct Recording {
    pub region: Rect,
    pub rate: FrameRate,
    pub frames: SpooledFrames,
    /// Why it has ended before the user ended it.
    pub ended_early: Option<ScreenError>,
}

impl Recording {
    /// How long the video plays. This is less than the real time when the screen could not be read as
    /// fast as planned.
    pub fn seconds(&self) -> f64 {
        self.frames.count() as f64 / self.rate.per_second()
    }
}
