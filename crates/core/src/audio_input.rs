//! Recording the voice of the user.

use std::fmt;
use std::time::Duration;

use crate::device_reference::DeviceReference;

/// One phrase, mixed down to one channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    /// Average loudness, 1.0 is the loudest possible sound.
    pub rms: f64,
    /// Loudest sample, on the same scale.
    pub peak: f64,
    /// [`InputInfo::description`] of the microphone it came from.
    pub input: String,
}

impl Recording {
    pub fn duration_seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.sample_rate)
    }

    /// Whether the microphone was muted or delivered nothing but its own faint noise.
    pub fn is_silent(&self) -> bool {
        self.rms < 1e-4 && self.peak < 1e-3
    }
}

/// The microphone that has really been opened. It can differ from the configured one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputInfo {
    /// For the user.
    pub label: String,
    /// For the log.
    pub description: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputDevice {
    /// Position in the device list. It changes when devices come and go.
    pub index: i64,
    pub name: String,
    pub host_api: String,
    pub channels: u32,
    pub default_sample_rate: f64,
    pub is_default: bool,
}

impl InputDevice {
    /// Whether the user has named this microphone. The system default names none.
    ///
    /// A name may stand anywhere in the device name, in any letter case: each host API has its own version
    /// of the name, for example a shortened one.
    pub fn matches(&self, reference: &DeviceReference) -> bool {
        match reference {
            DeviceReference::SystemDefault => false,
            DeviceReference::Index(index) => self.index == *index,
            DeviceReference::Name(name) => self.name.to_lowercase().contains(&name.to_lowercase()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// The driver has not answered. It has been given up, the next start uses a new connection.
    TimedOut,
    Failed(String),
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => formatter.write_str("the audio driver does not answer"),
            Self::Failed(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for StartError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioError(pub String);

impl fmt::Display for AudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for AudioError {}

/// How long the start of a recording waits for the driver.
pub const START_LIMIT: Duration = Duration::from_secs(3);
/// How long the warm-up waits for the driver.
pub const WARM_UP_LIMIT: Duration = Duration::from_secs(5);

pub trait AudioInput: Send + Sync {
    /// Opens the microphone and begins to record, within [`START_LIMIT`].
    fn start(&self) -> Result<InputInfo, StartError>;

    /// Opens the microphone without recording, so that the next start is quick. Has [`WARM_UP_LIMIT`].
    fn warm_up(&self) -> Result<InputInfo, StartError>;

    /// Ends the recording. `None` when nothing has been captured.
    ///
    /// Records on for 150 ms first, so that the last word is complete. The caller waits for that.
    fn stop(&self) -> Result<Option<Recording>, AudioError>;

    /// Takes effect at once, or after the recording that is running.
    fn set_device(&self, device: DeviceReference) -> Result<(), AudioError>;

    /// Label of the microphone that was opened for the latest choice, or else of this choice.
    fn device_label(&self) -> String;

    fn devices(&self) -> Result<Vec<InputDevice>, AudioError>;

    /// Ends everything. Waits at most 1 s for the driver.
    fn close(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording(rms: f64, peak: f64) -> Recording {
        Recording { samples: vec![0.0; 8000], sample_rate: 16_000, rms, peak, input: String::new() }
    }

    #[test]
    fn a_microphone_is_named_by_its_index_or_a_part_of_its_name() {
        let microphone = InputDevice {
            index: 7,
            name: "Микрофон (HP 320 FHD Webcam)".to_owned(),
            host_api: "MME".to_owned(),
            channels: 2,
            default_sample_rate: 44_100.0,
            is_default: true,
        };
        for reference in ["7", "HP 320", "hp 320 fhd", "микрофон"] {
            assert!(microphone.matches(&DeviceReference::parse(reference)), "{reference}");
        }
        for reference in ["", "default", "1", "HP  321", "MME"] {
            assert!(!microphone.matches(&DeviceReference::parse(reference)), "{reference}");
        }
    }

    #[test]
    fn duration_follows_from_the_number_of_samples() {
        assert_eq!(recording(0.0, 0.0).duration_seconds(), 0.5);
    }

    #[test]
    fn silence_needs_a_low_average_and_a_low_peak() {
        assert!(recording(0.0, 0.0).is_silent());
        assert!(recording(9.9e-5, 9.9e-4).is_silent());
        assert!(!recording(1e-4, 0.0).is_silent());
        assert!(!recording(0.0, 1e-3).is_silent());
    }
}
