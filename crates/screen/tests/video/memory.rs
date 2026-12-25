//! How much memory a recording takes while it runs. Each one runs in a process of its own, because the memory
//! of the other tests must not be counted.

use std::alloc::{GlobalAlloc, Layout, System};
use std::env;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

use tool_core::screen::{Rect, RegionCapture, RegionGrabber, ScreenError};
use tool_screen::video::pacing::FrameRate;
use tool_screen::video::recorder::{Recorder, ScreenRecorder};

use crate::video::support::{gray, noise};

/// Width, height and number of the frames that this process shall record, as in `1920 1080 150`.
///
/// Set by hand, it gives the peak for a real size. 150 frames are ten seconds of a usual recording:
/// `cargo test -p tool-screen --test all video::memory -- --nocapture`
const RECORDED: &str = "RECORDED_FRAMES";

const PEAK_LINE: &str = "peak of the memory in bytes: ";

/// Eight frames wait in the queue. The others are read, compared, compressed or painted at this moment.
const MOST_FRAMES_IN_MEMORY: usize = 16;

/// The memory that this process has allocated, and the most that it ever was.
struct CountingAllocator {
    allocated: AtomicUsize,
    peak: AtomicUsize,
}

#[global_allocator]
static MEMORY: CountingAllocator =
    CountingAllocator { allocated: AtomicUsize::new(0), peak: AtomicUsize::new(0) };

// SAFETY: every call goes on to the allocator of the system unchanged.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let allocated = self.allocated.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        self.peak.fetch_max(allocated, Ordering::Relaxed);
        // SAFETY: the caller keeps the conditions of this very function.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        self.allocated.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: the memory comes from the same allocator with the same layout.
        unsafe { System.dealloc(pointer, layout) }
    }
}

/// A still picture through which a stripe of noise moves, so that every frame has to be stored.
struct MovingStripe {
    still: Vec<u8>,
    stripe: Vec<u8>,
    count: usize,
    last: usize,
}

impl RegionGrabber for MovingStripe {
    fn grab(&mut self, rgb: &mut [u8]) -> Result<(), ScreenError> {
        if self.count == self.last {
            return Err(ScreenError::new("all frames have been painted"));
        }
        self.count += 1;
        rgb.copy_from_slice(&self.still);
        let begin = self.count * 3 % (rgb.len() - self.stripe.len());
        rgb[begin..begin + self.stripe.len()].copy_from_slice(&self.stripe);
        Ok(())
    }
}

struct MovingScreen {
    frames: usize,
}

impl RegionCapture for MovingScreen {
    fn open(&self, Rect { width, height, .. }: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError> {
        let still = gray((width, height), 200);
        let stripe = noise((width, height / 10), 1);
        Ok(Box::new(MovingStripe { still, stripe, count: 0, last: self.frames }))
    }
}

/// Records as fast as the frames can be stored, into a temporary file like the program.
fn record(width: u32, height: u32, frames: usize) {
    let recorder = ScreenRecorder::new(Arc::new(MovingScreen { frames }), env::temp_dir());
    let (sender, ended) = mpsc::channel();
    let on_ended = Box::new(move || sender.send(()).expect("a test that listens"));
    let rate = FrameRate::new(1e9).expect("a frame rate");
    let active = recorder.start(Rect { x: 0, y: 0, width, height }, rate, on_ended).expect("a recording");
    ended.recv().expect("the end of the recording");
    let recording = active.finish().expect("a finished recording");
    assert_eq!(recording.frames.count(), frames, "{:?}", recording.ended_early);
}

/// This test, started once more for a single recording.
fn peak_of_another_process(width: u32, height: u32, frames: usize) -> usize {
    let output = Command::new(env::current_exe().expect("a test program"))
        .args([
            "--exact",
            "video::memory::the_memory_does_not_grow_with_the_length_of_a_recording",
            "--nocapture",
        ])
        .env(RECORDED, format!("{width} {height} {frames}"))
        .output()
        .expect("a test program");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}\n{}", String::from_utf8_lossy(&output.stderr));
    let peak = text.lines().find_map(|line| line.strip_prefix(PEAK_LINE)).expect("the peak");
    peak.parse().expect("a number")
}

#[test]
fn the_memory_does_not_grow_with_the_length_of_a_recording() {
    if let Ok(recorded) = env::var(RECORDED) {
        let numbers: Vec<u32> = recorded.split(' ').map(|number| number.parse().expect("a number")).collect();
        let [width, height, frames] = numbers[..] else { panic!("three numbers, not {recorded}") };
        record(width, height, frames as usize);
        return println!("\n{PEAK_LINE}{}", MEMORY.peak.load(Ordering::Relaxed));
    }
    let (width, height) = (320, 180);
    let limit = MOST_FRAMES_IN_MEMORY * gray((width, height), 0).len();
    for frames in [40, 400] {
        let peak = peak_of_another_process(width, height, frames);
        assert!(peak < limit, "{frames} frames took {peak} bytes, more than {limit}");
    }
}
