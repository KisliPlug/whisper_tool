//! Loudness of the microphone, shared between the recorder and the level meter.

use std::sync::atomic::{AtomicU32, Ordering};

/// Root mean square of the latest audio block, from 0 to 1.
///
/// It lives as long as the application, so replacing a hung recorder does not cut the meter off.
#[derive(Debug, Default)]
pub struct InputLevel(AtomicU32);

impl InputLevel {
    pub fn set(&self, level: f32) {
        self.0.store(level.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}
