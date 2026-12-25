//! When the next frame of a recording is due.

use std::time::Duration;

/// Frames per second. The number is positive and finite, and the time between two frames fits in a
/// [`Duration`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRate(f64);

impl FrameRate {
    /// Used when the configured number is not a frame rate.
    pub const DEFAULT: Self = Self(15.0);

    /// `None` when no schedule can be made from the number.
    pub fn new(per_second: f64) -> Option<Self> {
        let usable = per_second.is_finite() && Duration::try_from_secs_f64(1.0 / per_second).is_ok();
        usable.then_some(Self(per_second))
    }

    pub const fn per_second(self) -> f64 {
        self.0
    }
}

/// The schedule of the frames.
///
/// A frame that takes too long starts a new schedule. Trying to catch up would record a burst of frames.
#[derive(Clone, Copy, Debug)]
pub struct Pacer {
    interval: f64,
    due: f64,
}

impl Pacer {
    /// The first frame is due at once. All times are seconds on the same clock.
    pub fn new(rate: FrameRate, now: f64) -> Self {
        Self { interval: 1.0 / rate.per_second(), due: now }
    }

    /// Plans the next frame after one has been read, and returns the seconds until then.
    pub fn next_pause(&mut self, now: f64) -> f64 {
        self.due += self.interval;
        let pause = self.due - now;
        if pause > 0.0 {
            return pause;
        }
        self.due = now;
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_that_give_a_schedule_are_frame_rates() {
        for rate in [15.0, 29.97, 0.01, 1e-19, 1e300] {
            assert_eq!(FrameRate::new(rate).map(FrameRate::per_second), Some(rate));
        }
        for rate in [0.0, -0.0, -15.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e-300] {
            assert_eq!(FrameRate::new(rate), None, "{rate}");
        }
        assert_eq!(FrameRate::new(15.0), Some(FrameRate::DEFAULT));
    }
}
