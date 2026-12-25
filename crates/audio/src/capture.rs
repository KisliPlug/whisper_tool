//! The sound of one open microphone, shared by the driver and the audio thread.

use std::mem;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tool_core::input_level::InputLevel;
use tool_core::mutex::lock;

use crate::signal::Loudness;

/// Room for this much sound is made in advance: the driver should not have to wait for memory.
const RESERVED_SECONDS: usize = 30;

/// Blocks come many times a second, also from a silent room.
const LONGEST_PAUSE: Duration = Duration::from_secs(1);
/// Opening takes up to five seconds, and then a Bluetooth headset may need some more for its first block.
const LONGEST_WAIT_FOR_FIRST_BLOCK: Duration = Duration::from_secs(10);

/// Receives blocks from the driver and keeps them while a recording runs.
pub(crate) struct Capture {
    buffer: Mutex<Buffer>,
    level: Arc<InputLevel>,
}

struct Buffer {
    is_recording: bool,
    captured: Captured,
    /// The next block arrives before this moment, or never.
    next_block_until: Instant,
}

/// What has arrived during a recording.
#[derive(Default)]
pub(crate) struct Captured {
    pub(crate) samples: Vec<f32>,
    /// The driver has lost sound, because the computer was too busy to fetch it.
    pub(crate) has_overflowed: bool,
}

impl Capture {
    /// For a microphone that somebody begins to open now.
    pub(crate) fn new(level: Arc<InputLevel>, now: Instant) -> Self {
        let next_block_until = now + LONGEST_WAIT_FOR_FIRST_BLOCK;
        let buffer = Buffer { is_recording: false, captured: Captured::default(), next_block_until };
        Self { buffer: Mutex::new(buffer), level }
    }

    pub(crate) fn begin(&self, sample_rate: u32) {
        let samples = Vec::with_capacity(RESERVED_SECONDS * sample_rate as usize);
        let mut buffer = lock(&self.buffer);
        buffer.is_recording = true;
        buffer.captured = Captured { samples, has_overflowed: false };
        self.level.set(0.0);
    }

    /// Ends the recording. No block can be added to it any more, not even one that is on its way.
    pub(crate) fn finish(&self) -> Captured {
        let mut buffer = lock(&self.buffer);
        buffer.is_recording = false;
        self.level.set(0.0);
        mem::take(&mut buffer.captured)
    }

    pub(crate) fn is_recording(&self) -> bool {
        lock(&self.buffer).is_recording
    }

    /// Whether the driver still delivers sound. A headset that has lost its connection does not, although its
    /// driver says that all is well.
    pub(crate) fn is_alive(&self, now: Instant) -> bool {
        now <= lock(&self.buffer).next_block_until
    }

    /// Called by the driver, which must not be held up.
    pub(crate) fn receive(&self, block: &[f32], has_overflowed: bool, now: Instant) {
        let mut buffer = lock(&self.buffer);
        buffer.next_block_until = now + LONGEST_PAUSE;
        if !buffer.is_recording {
            return;
        }
        buffer.captured.samples.extend_from_slice(block);
        buffer.captured.has_overflowed |= has_overflowed;
        if !block.is_empty() {
            // Under the lock, so that the level cannot come back after the end of the recording.
            self.level.set(Loudness::of(block).rms as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use tool_fixtures::Case;

    use super::*;
    use crate::fixtures::{number, replay, samples};

    fn capture_with_level() -> (Capture, Arc<InputLevel>) {
        let level = Arc::<InputLevel>::default();
        (Capture::new(Arc::clone(&level), Instant::now()), level)
    }

    #[test]
    fn level_replays_recorded_cases() {
        const CHANGED: &[(usize, &str)] = &[
            (9, "a broken sample does not hide the others"),
            (10, "a broken sample does not hide the others"),
            (11, "nothing but broken samples is silence"),
            (12, "the squares of huge samples do not overflow any more"),
        ];
        replay("callback_level", CHANGED, |Case { index, input, output }| {
            let (capture, level) = capture_with_level();
            capture.begin(16_000);
            capture.receive(&samples(&input), false, Instant::now());
            let level = f64::from(level.get());
            assert!((level - number(&output)).abs() < 1e-6, "case {index}: {level}");
        });
    }

    #[test]
    fn the_level_is_always_a_number() {
        let (capture, level) = capture_with_level();
        capture.begin(16_000);
        for (block, expected) in [
            ([f32::NAN, 0.5, -0.5], 0.5),
            ([f32::INFINITY, 0.5, f32::NEG_INFINITY], 0.5),
            ([f32::NAN; 3], 0.0),
            ([1e20; 3], 1e20),
        ] {
            capture.receive(&block, false, Instant::now());
            assert_eq!(level.get(), expected, "{block:?}");
        }
    }

    #[test]
    fn sound_counts_only_during_a_recording() {
        let (capture, level) = capture_with_level();
        let now = Instant::now();
        capture.receive(&[0.5], true, now);
        capture.begin(16_000);
        assert_eq!(level.get(), 0.0);
        capture.receive(&[0.25], false, now);
        assert_eq!(level.get(), 0.25);

        let captured = capture.finish();
        assert_eq!(captured.samples, [0.25]);
        assert!(!captured.has_overflowed);
        assert_eq!(level.get(), 0.0);

        capture.receive(&[0.5], true, now);
        assert_eq!(level.get(), 0.0);
        assert!(capture.finish().samples.is_empty());
    }

    #[test]
    fn a_microphone_is_alive_as_long_as_blocks_arrive() {
        let begin = Instant::now();
        let after = |seconds| begin + Duration::from_secs_f64(seconds);
        let capture = Capture::new(Arc::default(), begin);
        assert!(capture.is_alive(after(10.0)), "a headset takes its time");
        assert!(!capture.is_alive(after(10.1)));

        for second in [4.0, 5.0, 6.0] {
            capture.receive(&[0.0], false, after(second));
        }
        assert!(capture.is_alive(after(7.0)));
        assert!(!capture.is_alive(after(7.1)));

        capture.begin(16_000);
        capture.finish();
        assert!(!capture.is_alive(after(7.1)), "a recording alone is no sign of life");
    }
}
