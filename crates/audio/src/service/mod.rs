//! The microphone as the application sees it: every call returns in time, whatever a driver does.

mod thread;

#[cfg(test)]
mod tests;

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::audio_input::{
    AudioError, AudioInput, InputDevice, InputInfo, Recording, START_LIMIT, StartError, WARM_UP_LIMIT,
};
use tool_core::device_reference::DeviceReference;
use tool_core::input_level::InputLevel;
use tool_core::mutex::lock;
use tool_os::error_text;

use self::thread::{AudioThread, Command, DismissedThread};
use crate::devices::wish_label;
use crate::portaudio;
use crate::recorder::{AudioOptions, RecorderPorts};

/// The last syllable is still on its way through the driver when the key goes up.
const TAIL: Duration = Duration::from_millis(150);

/// A driver that has swallowed so many threads would swallow the next one too.
const MAX_DISMISSED_THREADS: usize = 3;

/// How long a caller waits for the audio thread.
struct Limits {
    start: Duration,
    warm_up: Duration,
    /// Taking a recording needs no driver, but an earlier command can be in the way.
    stop: Duration,
    list_devices: Duration,
    close: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start: START_LIMIT,
            warm_up: WARM_UP_LIMIT,
            stop: Duration::from_secs(5),
            list_devices: Duration::from_secs(5),
            close: Duration::from_secs(1),
        }
    }
}

/// Records with one microphone at a time.
///
/// Drivers can hang, above all those of Bluetooth headsets. The thread that waits for the driver is then left
/// alone, and the next call gets a new one. When the driver answers at last, the old thread closes its
/// microphone and ends.
pub struct AudioService {
    ports: RecorderPorts,
    limits: Limits,
    /// Lets the time of [`TAIL`] pass.
    pause: Box<dyn Fn(Duration) + Send + Sync>,
    state: Mutex<State>,
}

struct State {
    /// With the latest choice of the user, for the next thread.
    options: AudioOptions,
    /// Begins with the first command.
    thread: Option<AudioThread>,
    dismissed: Vec<DismissedThread>,
    /// Belongs to the microphone that has been opened for the latest choice.
    opened_label: Option<String>,
    is_closed: bool,
}

impl AudioService {
    /// Touches no driver before the first use.
    pub fn new(options: AudioOptions, level: Arc<InputLevel>, log: Arc<dyn ActivityLog>) -> Self {
        let connect = Arc::new(portaudio::connect);
        Self::with_ports(options, RecorderPorts { connect, level, log, known_devices: Arc::default() })
    }

    fn with_ports(options: AudioOptions, ports: RecorderPorts) -> Self {
        let state =
            State { options, thread: None, dismissed: Vec::new(), opened_label: None, is_closed: false };
        Self {
            ports,
            limits: Limits::default(),
            pause: Box::new(std::thread::sleep),
            state: Mutex::new(state),
        }
    }

    fn open(
        &self,
        limit: Duration,
        command: impl FnOnce(Sender<Result<InputInfo, String>>) -> Command,
    ) -> Result<InputInfo, StartError> {
        let wish = lock(&self.state).options.device.clone();
        let opened = self.request(limit, command).and_then(|answer| answer.map_err(StartError::Failed));
        let mut state = lock(&self.state);
        if state.options.device == wish {
            state.opened_label = opened.as_ref().ok().map(|info| info.label.clone());
        }
        opened
    }

    /// Waits for the answer of the audio thread. A thread that does not give it in time is replaced.
    fn request<T>(
        &self,
        limit: Duration,
        command: impl FnOnce(Sender<T>) -> Command,
    ) -> Result<T, StartError> {
        let (sender, answer) = mpsc::channel();
        let thread = self.send(command(sender))?;
        answer.recv_timeout(limit).map_err(|error| {
            self.give_up(thread);
            match error {
                RecvTimeoutError::Timeout => StartError::TimedOut,
                RecvTimeoutError::Disconnected => {
                    StartError::Failed("the audio thread has ended without an answer".to_owned())
                }
            }
        })
    }

    /// Returns the thread that has got the command.
    fn send(&self, command: Command) -> Result<ThreadId, StartError> {
        let mut state = lock(&self.state);
        if state.is_closed {
            return Err(StartError::Failed("the audio service has been closed".to_owned()));
        }
        let thread = match state.thread.take() {
            Some(thread) => thread,
            None => self.new_thread(&mut state)?,
        };
        thread.send(command);
        let id = thread.id();
        state.thread = Some(thread);
        Ok(id)
    }

    fn new_thread(&self, state: &mut State) -> Result<AudioThread, StartError> {
        state.dismissed.retain(|thread| !thread.has_ended());
        if state.dismissed.len() >= MAX_DISMISSED_THREADS {
            // Not `TimedOut` itself: this caller has not waited, and no thread is replaced.
            return Err(StartError::Failed(StartError::TimedOut.to_string()));
        }
        AudioThread::spawn(state.options.clone(), self.ports.clone())
            .map_err(|error| StartError::Failed(error_text(&error)))
    }

    /// Another caller may have given up the same thread already.
    fn give_up(&self, id: ThreadId) {
        let mut state = lock(&self.state);
        if let Some(thread) = state.thread.take_if(|thread| thread.id() == id) {
            state.dismissed.push(thread.dismiss());
        }
    }
}

impl AudioInput for AudioService {
    fn start(&self) -> Result<InputInfo, StartError> {
        self.open(self.limits.start, Command::Start)
    }

    fn warm_up(&self) -> Result<InputInfo, StartError> {
        self.open(self.limits.warm_up, Command::WarmUp)
    }

    fn stop(&self) -> Result<Option<Recording>, AudioError> {
        (self.pause)(TAIL);
        self.request(self.limits.stop, Command::Stop).map_err(|error| AudioError(error.to_string()))
    }

    fn set_device(&self, device: DeviceReference) -> Result<(), AudioError> {
        let mut state = lock(&self.state);
        if state.options.device == device {
            return Ok(());
        }
        if let Some(thread) = &state.thread {
            thread.send(Command::SetDevice(device.clone()));
        }
        state.options.device = device;
        state.opened_label = None;
        Ok(())
    }

    fn device_label(&self) -> String {
        let state = lock(&self.state);
        let known_devices = lock(&self.ports.known_devices);
        state.opened_label.clone().unwrap_or_else(|| wish_label(&state.options.device, &known_devices))
    }

    fn devices(&self) -> Result<Vec<InputDevice>, AudioError> {
        let answer = self.request(self.limits.list_devices, Command::ListDevices);
        answer.map_err(|error| AudioError(error.to_string()))?.map_err(AudioError)
    }

    fn close(&self) {
        let thread = {
            let mut state = lock(&self.state);
            state.is_closed = true;
            state.thread.take()
        };
        let Some(thread) = thread else { return };
        if !thread.dismiss().wait(self.limits.close) {
            let reason = StartError::TimedOut;
            self.ports.log.warning(&format!("AUDIO_WARN   | stream close failed: {reason}"));
        }
    }
}
