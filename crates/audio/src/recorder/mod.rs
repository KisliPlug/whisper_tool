//! Opens microphones, records, and decides when a microphone is closed again.
//!
//! All of it runs on the audio thread, where a driver may take as long as it likes.

#[cfg(test)]
mod replay;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::audio_input::{InputDevice, InputInfo, Recording};
use tool_core::device_reference::DeviceReference;
use tool_core::input_level::InputLevel;
use tool_core::mutex::lock;
use tool_core::stop_switch::StopSwitch;

use crate::capture::Capture;
use crate::devices::{Reason, candidates, label, log_text};
use crate::host::{AudioHost, Connect, InputStream};
use crate::signal::{Loudness, resample};

/// How the microphone is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOptions {
    pub device: DeviceReference,
    /// Samples per second of a finished recording.
    pub sample_rate: u32,
    /// Samples per second that the driver is asked for. `None` takes what each microphone usually delivers.
    pub input_sample_rate: Option<u32>,
    /// How long a microphone stays open after its last use, so that the next recording begins at once.
    pub keepalive: Duration,
}

/// What a recorder shares with the rest of the application, and with the recorder that replaces it.
#[derive(Clone)]
pub(crate) struct RecorderPorts {
    pub(crate) connect: Connect,
    pub(crate) level: Arc<InputLevel>,
    pub(crate) log: Arc<dyn ActivityLog>,
    /// The latest device list, also for those who must not wait for the audio thread.
    pub(crate) known_devices: Arc<Mutex<Vec<InputDevice>>>,
}

pub(crate) struct Recorder {
    options: AudioOptions,
    ports: RecorderPorts,
    /// Used when nobody waits for this recorder any more.
    dismissal: StopSwitch,
    /// Exists at least as long as a microphone is open.
    host: Option<Box<dyn AudioHost>>,
    microphone: Option<OpenMicrophone>,
    /// The next choice of the user. It may have to wait for the end of a recording.
    waiting_device: Option<DeviceReference>,
    /// When the unused microphone is closed.
    idle_deadline: Option<Instant>,
}

struct OpenMicrophone {
    stream: Box<dyn InputStream>,
    capture: Arc<Capture>,
    /// Samples per second that the driver delivers.
    sample_rate: u32,
    info: InputInfo,
    /// Whether the user has chosen it by its name. Then no other one can be better.
    is_named: bool,
}

impl Recorder {
    pub(crate) fn new(options: AudioOptions, ports: RecorderPorts, dismissal: StopSwitch) -> Self {
        Self {
            options,
            ports,
            dismissal,
            host: None,
            microphone: None,
            waiting_device: None,
            idle_deadline: None,
        }
    }

    /// Makes sure that a microphone is open. One that is still good is used again.
    pub(crate) fn open(&mut self, now: Instant) -> Result<InputInfo, String> {
        self.idle_deadline = None;
        if let Some(microphone) = self.good_microphone(now) {
            return Ok(microphone.info.clone());
        }
        self.close_microphone();
        // `filter` drops an outdated host before the new one begins. Together they would share the old list.
        let host = match self.host.take().filter(|host| !host.is_outdated()) {
            Some(host) => host,
            None => self.connect()?,
        };
        let opened = self.open_any(&*host, now);
        self.host = Some(host);
        let microphone = opened?;
        let info = microphone.info.clone();
        self.microphone = Some(microphone);
        Ok(info)
    }

    /// Begins to record with the open microphone. A recording that is running goes on.
    pub(crate) fn record(&self) {
        if let Some(microphone) = &self.microphone
            && !microphone.capture.is_recording()
        {
            microphone.capture.begin(microphone.sample_rate);
        }
    }

    /// Ends the recording. `None` when there is none, or when no sound has arrived.
    pub(crate) fn take_recording(&self) -> Option<Recording> {
        let microphone = self.microphone.as_ref()?;
        let captured = microphone.capture.finish();
        if captured.has_overflowed {
            self.ports.log.warning("AUDIO_STATUS | input overflow");
        }
        if captured.samples.is_empty() {
            return None;
        }
        let sample_rate = self.options.sample_rate;
        let samples = resample(captured.samples, microphone.sample_rate, sample_rate);
        let Loudness { rms, peak } = Loudness::of(&samples);
        Some(Recording { samples, sample_rate, rms, peak, input: microphone.info.description.clone() })
    }

    /// Chooses the microphone for the time after the current recording. [`settle`](Self::settle) applies it.
    pub(crate) fn set_device(&mut self, device: DeviceReference) {
        self.waiting_device = Some(device);
    }

    /// Belongs after every command: closes a microphone that nobody needs any more, now or after a while.
    pub(crate) fn settle(&mut self, now: Instant) {
        if self.is_recording() {
            return;
        }
        if let Some(device) = self.waiting_device.take().filter(|device| *device != self.options.device) {
            self.options.device = device;
            self.close_microphone();
        }
        if self.options.keepalive.is_zero() {
            self.close_microphone();
        } else if self.microphone.is_some() && self.idle_deadline.is_none() {
            // Without a result the time is so long that it never ends.
            self.idle_deadline = now.checked_add(self.options.keepalive);
        }
    }

    pub(crate) fn idle_deadline(&self) -> Option<Instant> {
        self.idle_deadline
    }

    pub(crate) fn close_if_idle(&mut self, now: Instant) {
        if self.idle_deadline.is_some_and(|deadline| deadline <= now) {
            self.close_microphone();
        }
    }

    /// Reads the device list again, except during a recording, or while the list is right and a good microphone
    /// is open.
    pub(crate) fn devices(&mut self, now: Instant) -> Result<Vec<InputDevice>, String> {
        let is_right = self.host.as_ref().is_some_and(|host| !host.is_outdated());
        let may_stay = is_right && self.good_microphone(now).is_some();
        if !may_stay && !self.is_recording() {
            self.close();
            self.host = Some(self.connect()?);
        }
        Ok(lock(&self.ports.known_devices).clone())
    }

    /// Ends everything, also a recording.
    pub(crate) fn close(&mut self) {
        self.close_microphone();
        self.host = None;
    }

    fn is_recording(&self) -> bool {
        self.microphone.as_ref().is_some_and(|open| open.capture.is_recording())
    }

    /// The open microphone, unless it should be opened again.
    ///
    /// After microphones have come or gone there may be a better one. A headset that is just connecting changes the
    /// list several times, and each opening of it takes seconds.
    fn good_microphone(&self, now: Instant) -> Option<&OpenMicrophone> {
        let host = self.host.as_ref()?;
        let is_good = |open: &&OpenMicrophone| {
            open.capture.is_recording()
                || (open.stream.is_active()
                    && open.capture.is_alive(now)
                    && (open.is_named || !host.is_outdated()))
        };
        self.microphone.as_ref().filter(is_good)
    }

    fn connect(&self) -> Result<Box<dyn AudioHost>, String> {
        let host = (self.ports.connect)()?;
        *lock(&self.ports.known_devices) = host.input_devices().to_vec();
        Ok(host)
    }

    /// Tries one microphone after the other. If none works, the error is that of the last one.
    fn open_any(&self, host: &dyn AudioHost, now: Instant) -> Result<OpenMicrophone, String> {
        let candidates = candidates(&self.options.device, host.input_devices());
        let mut last_error = "no microphone input devices are available".to_owned();
        for (position, (reason, device)) in candidates.iter().enumerate() {
            if self.dismissal.is_stopped() {
                break;
            }
            let input = format!("input [{}] {}", device.index, label(device));
            match self.open_device(host, device, now) {
                Ok(microphone) => {
                    let is_first_choice = position == 0 && *reason == Reason::Requested;
                    let severity = if is_first_choice { Severity::Info } else { Severity::Warning };
                    let place = format!("candidate {}/{}", position + 1, candidates.len());
                    let wish = log_text(&self.options.device);
                    let line = format!("AUDIO_INPUT  | opened {input} ({place} for {wish})");
                    self.ports.log.write(severity, &line);
                    return Ok(microphone);
                }
                Err(error) => {
                    self.ports.log.warning(&format!("AUDIO_WARN   | {input} did not open: {error}"));
                    last_error = error;
                }
            }
        }
        Err(last_error)
    }

    fn open_device(
        &self,
        host: &dyn AudioHost,
        device: &InputDevice,
        now: Instant,
    ) -> Result<OpenMicrophone, String> {
        let sample_rate = capture_rate(&self.options, device);
        let capture = Arc::new(Capture::new(Arc::clone(&self.ports.level), now));
        let mut stream = host.open(device, sample_rate, Arc::clone(&capture))?;
        if let Err(error) = stream.start() {
            // This error says more than another one about closing what never worked.
            let _ = stream.close();
            return Err(error);
        }
        let label = label(device);
        let description = format!(
            "{label} | in={} default_sr={} capture_sr={sample_rate} output_sr={}",
            device.channels, device.default_sample_rate, self.options.sample_rate
        );
        let wish = &self.options.device;
        // A number means another microphone after the list has changed.
        let is_named = matches!(wish, DeviceReference::Name(_)) && device.matches(wish);
        Ok(OpenMicrophone { stream, capture, sample_rate, info: InputInfo { label, description }, is_named })
    }

    fn close_microphone(&mut self) {
        self.idle_deadline = None;
        let Some(mut microphone) = self.microphone.take() else { return };
        microphone.capture.finish();
        if microphone.stream.is_active()
            && let Err(error) = microphone.stream.stop()
        {
            self.ports.log.warning(&format!("AUDIO_WARN   | stream stop failed: {error}"));
        }
        if let Err(error) = microphone.stream.close() {
            self.ports.log.warning(&format!("AUDIO_WARN   | stream close failed: {error}"));
        }
    }
}

/// The rate that the driver is asked for.
fn capture_rate(options: &AudioOptions, device: &InputDevice) -> u32 {
    let usual_rate = Some(device.default_sample_rate as u32).filter(|rate| *rate > 0);
    options.input_sample_rate.or(usual_rate).unwrap_or(options.sample_rate)
}
