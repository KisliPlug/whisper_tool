//! Records a region: one thread reads the screen, another one stores the frames.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tool_core::screen::{Rect, RegionCapture, RegionGrabber, ScreenError};
use tool_core::stop_switch::StopSwitch;
use tool_os::{error_text, screen_error};

use super::Recording;
use super::limited_file::temporary_file;
use super::pacing::{FrameRate, Pacer};
use super::spool::{SpoolFile, SpoolWriter};

pub trait Recorder: Send + Sync {
    /// Returns when the screen is being read. `on_ended` runs on another thread when the recording ends
    /// although nobody has asked for it.
    fn start(
        &self,
        region: Rect,
        rate: FrameRate,
        on_ended: Box<dyn FnOnce() + Send>,
    ) -> Result<Box<dyn ActiveRecording>, ScreenError>;
}

/// Dropping it ends the recording without a result.
pub trait ActiveRecording: Send {
    /// Ends the recording and returns when all its frames are stored.
    fn finish(self: Box<Self>) -> Result<Recording, ScreenError>;
}

type OpenSpool = dyn Fn() -> io::Result<Box<dyn SpoolFile>> + Send + Sync;

pub struct ScreenRecorder {
    capture: Arc<dyn RegionCapture>,
    open_spool: Box<OpenSpool>,
}

impl ScreenRecorder {
    /// Keeps the frames in a temporary file. A recording ends when that would take the room for the files that will
    /// be saved in `output_folder`.
    pub fn new(capture: Arc<dyn RegionCapture>, output_folder: PathBuf) -> Self {
        Self::with_spool(capture, move || temporary_file(&output_folder))
    }

    /// `open_spool` creates the file for the frames of one recording.
    pub fn with_spool(
        capture: Arc<dyn RegionCapture>,
        open_spool: impl Fn() -> io::Result<Box<dyn SpoolFile>> + Send + Sync + 'static,
    ) -> Self {
        Self { capture, open_spool: Box::new(open_spool) }
    }
}

impl Recorder for ScreenRecorder {
    fn start(
        &self,
        region: Rect,
        rate: FrameRate,
        on_ended: Box<dyn FnOnce() + Send>,
    ) -> Result<Box<dyn ActiveRecording>, ScreenError> {
        let spool = (self.open_spool)()
            .and_then(|file| SpoolWriter::new(region.width, region.height, file))
            .map_err(|error| storage_error(&error))?;
        let frame_bytes = region.width as usize * region.height as usize * 3;
        let stop = StopSwitch::new();
        let (frames, stored) = mpsc::sync_channel(queue_length(frame_bytes));
        let (emptied, empty) = mpsc::channel();
        let reader = ScreenReader { rate, frame_bytes, stop: stop.clone(), frames, empty };
        let capture = Arc::clone(&self.capture);
        let (opened, result) = mpsc::channel();
        let storage = spawn("screen-spool", move || store_frames(spool, &stored, &emptied))?;
        let reading = spawn("screen-capture", move || {
            let mut grabber = match capture.open(region) {
                Ok(grabber) => grabber,
                Err(error) => return send_result(&opened, Err(error)),
            };
            let _notice = EndNotice { stop: reader.stop.clone(), on_ended: Some(on_ended) };
            send_result(&opened, Ok(()))?;
            reader.read_frames(grabber.as_mut())
        })?;
        result.recv().unwrap_or_else(|_| Err(crashed("reading the screen")))?;
        Ok(Box::new(ThreadedRecording { region, rate, stop: StopOnDrop(stop), reading, storage }))
    }
}

/// Tells the starter whether the screen can be read. It waits for this answer.
fn send_result(
    opened: &Sender<Result<(), ScreenError>>,
    result: Result<(), ScreenError>,
) -> Result<(), ScreenError> {
    opened.send(result).map_err(|_| ScreenError::new("nobody waits for the recording"))
}

fn spawn<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<JoinHandle<T>, ScreenError> {
    let thread = thread::Builder::new().name(name.to_owned()).spawn(work);
    thread.map_err(|error| screen_error(&error))
}

fn storage_error(error: &io::Error) -> ScreenError {
    ScreenError::new(format!("frames could not be stored: {}", error_text(error)))
}

fn crashed(work: &str) -> ScreenError {
    ScreenError::new(format!("{work} has crashed"))
}

/// How many frames may wait for the disk. When they are used up, reading the screen waits as well, so a
/// slow disk costs frames, not memory.
fn queue_length(frame_bytes: usize) -> usize {
    const MEMORY: usize = 64 << 20;
    (MEMORY / frame_bytes.max(1)).clamp(2, 8)
}

struct StopOnDrop(StopSwitch);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// Reports the end of the reading thread, also after a panic, unless the end was asked for.
struct EndNotice {
    stop: StopSwitch,
    on_ended: Option<Box<dyn FnOnce() + Send>>,
}

impl Drop for EndNotice {
    fn drop(&mut self) {
        if let Some(on_ended) = self.on_ended.take()
            && !self.stop.is_stopped()
        {
            on_ended();
        }
    }
}

struct ScreenReader {
    rate: FrameRate,
    frame_bytes: usize,
    stop: StopSwitch,
    frames: SyncSender<Vec<u8>>,
    /// Buffers of frames that have been stored.
    empty: Receiver<Vec<u8>>,
}

impl ScreenReader {
    fn read_frames(&self, grabber: &mut dyn RegionGrabber) -> Result<(), ScreenError> {
        let clock = Instant::now();
        let mut pacer = Pacer::new(self.rate, 0.0);
        while !self.stop.is_stopped() {
            let mut frame = self.empty.try_recv().unwrap_or_else(|_| vec![0; self.frame_bytes]);
            grabber.grab(&mut frame)?;
            if self.frames.send(frame).is_err() {
                // The storing thread has given up. Its result says why.
                return Ok(());
            }
            self.pause(pacer.next_pause(clock.elapsed().as_secs_f64()));
        }
        Ok(())
    }

    /// Sleeps in short parts, so that the end of a recording does not wait for a slow frame rate.
    fn pause(&self, seconds: f64) {
        const PART: Duration = Duration::from_millis(50);
        let started = Instant::now();
        // Rounding can lift the longest possible interval over the limit of the type.
        let pause = Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX);
        while !self.stop.is_stopped() {
            let left = pause.saturating_sub(started.elapsed());
            if left.is_zero() {
                return;
            }
            thread::sleep(left.min(PART));
        }
    }
}

/// Runs until the reading thread ends or a frame cannot be stored.
fn store_frames(
    mut spool: SpoolWriter,
    frames: &Receiver<Vec<u8>>,
    emptied: &Sender<Vec<u8>>,
) -> (SpoolWriter, io::Result<()>) {
    for frame in frames {
        match spool.append(frame) {
            Ok(buffer) => {
                // At the end nobody needs the buffer any more.
                let _ = emptied.send(buffer);
            }
            Err(error) => return (spool, Err(error)),
        }
    }
    (spool, Ok(()))
}

struct ThreadedRecording {
    region: Rect,
    rate: FrameRate,
    stop: StopOnDrop,
    reading: JoinHandle<Result<(), ScreenError>>,
    storage: JoinHandle<(SpoolWriter, io::Result<()>)>,
}

impl ActiveRecording for ThreadedRecording {
    fn finish(self: Box<Self>) -> Result<Recording, ScreenError> {
        let Self { region, rate, stop, reading, storage } = *self;
        drop(stop);
        let read = reading.join().unwrap_or_else(|_| Err(crashed("reading the screen")));
        let (spool, stored) = storage.join().map_err(|_| crashed("storing the frames"))?;
        let frames = spool.finish().map_err(|error| storage_error(&error))?;
        let ended_early = stored.map_err(|error| storage_error(&error)).and(read).err();
        Ok(Recording { region, rate, frames, ended_early })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_frames_take_little_memory() {
        assert_eq!(queue_length(640 * 480 * 3), 8);
        assert_eq!(queue_length(2560 * 1600 * 3), 5);
        assert_eq!(queue_length(7680 * 4320 * 3), 2);
        assert_eq!(queue_length(0), 8);
    }
}
