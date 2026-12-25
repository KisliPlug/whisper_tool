//! Microphone choice and capture.

mod capture;
mod devices;
mod host;
mod override_file;
mod portaudio;
mod recorder;
mod service;
mod signal;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod stage;

pub use override_file::{OverrideChange, OverrideFile};
pub use recorder::AudioOptions;
pub use service::AudioService;
pub use signal::resample;
