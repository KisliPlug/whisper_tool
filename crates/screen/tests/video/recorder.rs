use std::io::{self, Cursor, ErrorKind, Read, Seek, SeekFrom, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tool_core::screen::{Rect, RegionCapture, RegionGrabber, ScreenError};
use tool_fixtures::Case;
use tool_screen::video::Recording;
use tool_screen::video::pacing::{FrameRate, Pacer};
use tool_screen::video::recorder::{ActiveRecording, Recorder, ScreenRecorder};
use tool_screen::video::spool::SpoolFile;

use crate::video::support::{cases, frame_rate, list, noise};

const REGION: Rect = Rect { x: -5, y: 7, width: 16, height: 9 };
const FRAME_BYTES: usize = 16 * 9 * 3;
/// Only a test that hangs waits for so long.
const LIMIT: Duration = Duration::from_secs(60);

fn numbers(value: &Value) -> Vec<f64> {
    list(value).iter().map(|number| number.as_f64().expect("a number")).collect()
}

fn assert_close(actual: &[f64], recorded: &[f64], case: usize) {
    assert_eq!(actual.len(), recorded.len(), "case {case}");
    let is_close = |(actual, recorded): (&f64, &f64)| (actual - recorded).abs() < 1e-9;
    assert!(actual.iter().zip(recorded).all(is_close), "case {case}: {actual:?} is not {recorded:?}");
}

#[test]
fn frames_are_read_at_the_recorded_times() {
    for Case { index: case, input, output } in cases("recorder_pacing") {
        let rate = frame_rate(&input["fps"]);
        let durations = numbers(&input["grab_seconds_cycle"]);
        let mut durations = durations.iter().cycle();
        let stop = input["stop_at"].as_f64().unwrap();
        let (mut now, mut starts, mut pauses) = (0.0, Vec::new(), Vec::new());
        let mut pacer = Pacer::new(rate, now);
        while now < stop {
            starts.push(now);
            now += durations.next().unwrap();
            let pause = pacer.next_pause(now);
            if pause > 0.0 {
                pauses.push(pause);
                now += pause;
            }
        }
        assert_eq!(starts.len(), output["frame_count"], "case {case}");
        assert_close(&starts, &numbers(&output["grab_starts"]), case);
        assert_close(&pauses, &numbers(&output["sleeps"]), case);
        assert_close(&[now], &[output["loop_exit_at"].as_f64().unwrap()], case);
        let seconds = starts.len() as f64 / rate.per_second();
        assert_close(&[seconds], &[output["reported_duration"].as_f64().unwrap()], case);
    }
}

type Grab = dyn Fn(usize, &mut [u8]) -> Result<(), ScreenError> + Send + Sync;

/// A screen that is painted by a function. It gets the number of the frame.
struct PaintedScreen {
    grab: Arc<Grab>,
    grabbed: Sender<usize>,
}

struct PaintedGrabber {
    grab: Arc<Grab>,
    grabbed: Sender<usize>,
    count: usize,
}

impl RegionCapture for PaintedScreen {
    fn open(&self, region: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError> {
        assert_eq!(region, REGION);
        Ok(Box::new(PaintedGrabber { grab: Arc::clone(&self.grab), grabbed: self.grabbed.clone(), count: 0 }))
    }
}

impl RegionGrabber for PaintedGrabber {
    fn grab(&mut self, rgb: &mut [u8]) -> Result<(), ScreenError> {
        assert_eq!(rgb.len(), FRAME_BYTES);
        (self.grab)(self.count, rgb)?;
        self.count += 1;
        // Some tests do not listen until the end.
        let _ = self.grabbed.send(self.count);
        Ok(())
    }
}

/// A recording that runs, and what it tells the test.
struct Running {
    active: Box<dyn ActiveRecording>,
    /// The number of frames, each time one has been read. Closed when nothing is read any more.
    grabbed: Receiver<usize>,
    /// Gets a message when the recording ends by itself. Closed when it cannot end by itself any more.
    ended: Receiver<()>,
}

impl Running {
    fn wait_for_frames(&self, count: usize) {
        while self.grabbed.recv_timeout(LIMIT).expect("more frames") < count {}
    }

    fn wait_for_end(&self) {
        self.ended.recv_timeout(LIMIT).expect("the end of the recording");
    }
}

fn start(recorder: &ScreenRecorder, rate: f64, grabbed: Receiver<usize>) -> Running {
    let (sender, ended) = mpsc::channel();
    let on_ended = Box::new(move || sender.send(()).expect("a test that listens"));
    let rate = FrameRate::new(rate).expect("a frame rate");
    let active = recorder.start(REGION, rate, on_ended).expect("a recording");
    Running { active, grabbed, ended }
}

/// Starts a recording of a painted screen.
fn record(
    rate: f64,
    grab: impl Fn(usize, &mut [u8]) -> Result<(), ScreenError> + Send + Sync + 'static,
) -> Running {
    let (sender, grabbed) = mpsc::channel();
    let screen = PaintedScreen { grab: Arc::new(grab), grabbed: sender };
    start(
        &ScreenRecorder::with_spool(Arc::new(screen), || Ok(Box::new(Cursor::new(Vec::new())))),
        rate,
        grabbed,
    )
}

fn paint_number(count: usize, rgb: &mut [u8]) {
    rgb.fill(count as u8);
}

fn assert_numbered_frames(recording: &mut Recording) {
    for index in 0..recording.frames.count() {
        assert_eq!(recording.frames.read(index).expect("a frame"), [index as u8; FRAME_BYTES]);
    }
}

#[test]
fn all_frames_are_stored_in_order() {
    let running = record(1000.0, |count, rgb| {
        paint_number(count, rgb);
        Ok(())
    });
    running.wait_for_frames(40);
    let mut recording = running.active.finish().unwrap();
    assert!(recording.frames.count() >= 40);
    assert_eq!((recording.region, recording.ended_early.is_none()), (REGION, true));
    assert_eq!(recording.seconds(), recording.frames.count() as f64 / 1000.0);
    assert_numbered_frames(&mut recording);
    assert!(running.ended.recv().is_err(), "an ordinary end must not be reported");
}

#[test]
fn a_screen_that_cannot_be_read_any_more_ends_the_recording() {
    let running = record(1000.0, |count, rgb| {
        if count == 5 {
            return Err(ScreenError::new("the monitor is gone"));
        }
        paint_number(count, rgb);
        Ok(())
    });
    running.wait_for_end();
    let mut recording = running.active.finish().unwrap();
    assert_eq!(recording.frames.count(), 5);
    assert_eq!(recording.ended_early, Some(ScreenError::new("the monitor is gone")));
    assert_numbered_frames(&mut recording);
}

#[test]
fn a_panic_while_reading_ends_the_recording() {
    let running = record(1000.0, |count, rgb| {
        assert!(count < 3, "this panic belongs to the test");
        paint_number(count, rgb);
        Ok(())
    });
    running.wait_for_end();
    let recording = running.active.finish().unwrap();
    assert_eq!(recording.frames.count(), 3);
    assert_eq!(recording.ended_early, Some(ScreenError::new("reading the screen has crashed")));
}

/// The first frame is due at once and the second one after a quarter of an hour.
#[test]
fn the_end_does_not_wait_for_the_next_frame() {
    let running = record(0.001, |count, rgb| {
        paint_number(count, rgb);
        Ok(())
    });
    running.wait_for_frames(1);
    assert_eq!(running.active.finish().unwrap().frames.count(), 1);
}

#[test]
fn a_dropped_recording_stops_reading() {
    let running = record(1000.0, |_, _| Ok(()));
    running.wait_for_frames(1);
    drop(running.active);
    while running.grabbed.recv_timeout(LIMIT).is_ok() {}
    assert!(running.ended.recv().is_err(), "an ordinary end must not be reported");
}

#[test]
fn a_screen_that_cannot_be_opened_is_an_error() {
    struct BrokenScreen;

    impl RegionCapture for BrokenScreen {
        fn open(&self, _: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError> {
            Err(ScreenError::new("no screen"))
        }
    }

    let recorder = ScreenRecorder::new(Arc::new(BrokenScreen), std::env::temp_dir());
    let result =
        recorder.start(REGION, FrameRate::DEFAULT, Box::new(|| panic!("nothing has begun that could end")));
    assert_eq!(result.err(), Some(ScreenError::new("no screen")));
}

/// A file in memory that asks before every write.
struct GuardedFile<Permit> {
    file: Cursor<Vec<u8>>,
    permit: Permit,
}

impl<Permit: FnMut() -> io::Result<()>> Write for GuardedFile<Permit> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (self.permit)()?;
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<Permit> Read for GuardedFile<Permit> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl<Permit> Seek for GuardedFile<Permit> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

/// Records noise, so that every frame has to be written.
fn record_with_spool<Permit>(permit: impl Fn() -> Permit + Send + Sync + 'static) -> Running
where
    Permit: FnMut() -> io::Result<()> + Send + 'static,
{
    let (sender, grabbed) = mpsc::channel();
    let grab = |count: usize, rgb: &mut [u8]| {
        rgb.copy_from_slice(&noise((REGION.width, REGION.height), count as u32));
        Ok(())
    };
    let screen = PaintedScreen { grab: Arc::new(grab), grabbed: sender };
    let open = move || {
        let file = GuardedFile { file: Cursor::new(Vec::new()), permit: permit() };
        Ok(Box::new(file) as Box<dyn SpoolFile>)
    };
    start(&ScreenRecorder::with_spool(Arc::new(screen), open), 1000.0, grabbed)
}

#[test]
fn a_full_disk_ends_the_recording_and_keeps_the_frames_before() {
    let running = record_with_spool(|| {
        let mut written = 0;
        move || {
            written += 1;
            if written > 4 { Err(io::Error::from(ErrorKind::StorageFull)) } else { Ok(()) }
        }
    });
    running.wait_for_end();
    let mut recording = running.active.finish().unwrap();
    assert_eq!(recording.frames.count(), 4);
    let reason = recording.ended_early.as_ref().unwrap().to_string();
    assert!(reason.starts_with("frames could not be stored: "), "{reason}");
    assert_eq!(recording.frames.read(3).unwrap(), noise((REGION.width, REGION.height), 3));
}

/// Eight frames wait in the queue, one is being written, and one more has been read and waits for a place.
#[test]
fn a_slow_disk_stops_the_reading_instead_of_filling_the_memory() {
    const MOST: usize = 8 + 1 + 1;
    let (release, released) = mpsc::channel::<()>();
    let released = Arc::new(Mutex::new(released));
    let running = record_with_spool(move || {
        let released = Arc::clone(&released);
        move || {
            let released = released.lock().expect("no panic with the lock");
            // Without a message the disk is stuck. A closed channel lets everything through.
            let _ = released.recv();
            Ok(())
        }
    });
    running.wait_for_frames(MOST);
    let more = running.grabbed.recv_timeout(Duration::from_millis(300));
    assert!(more.is_err(), "{more:?} frames have been read");
    drop(release);
    running.wait_for_frames(MOST + 5);
    let recording = running.active.finish().unwrap();
    assert!(recording.frames.count() >= MOST + 5);
    assert_eq!(recording.ended_early, None);
}
