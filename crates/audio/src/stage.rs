//! A scripted audio system. It writes down what happens to it, and it fails or hangs when a test says so.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::audio_input::InputDevice;

use crate::capture::Capture;
use crate::host::{AudioHost, InputStream};
use crate::recorder::RecorderPorts;

/// Long enough for a computer that is busy with other work.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

/// Index of the microphone that the scripted system uses by default.
pub(crate) const BUILT_IN: i64 = 1;
pub(crate) const WEBCAM: i64 = 3;

pub(crate) fn microphone(index: i64, name: &str) -> InputDevice {
    InputDevice {
        index,
        name: name.to_owned(),
        host_api: "MME".to_owned(),
        channels: 1,
        default_sample_rate: 48_000.0,
        is_default: index == BUILT_IN,
    }
}

/// Microphones are named by their index.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Connected,
    Disconnected,
    /// Somebody tries to open a microphone, at this sample rate.
    Opening(i64, u32),
    Starting(i64),
    Stopping(i64),
    Closing(i64),
    Logged(Severity, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    Open,
    Start,
    Stop,
    Close,
}

#[derive(Clone, Default)]
pub(crate) struct Stage(Arc<Scene>);

#[derive(Default)]
struct Scene {
    script: Mutex<Script>,
    changed: Condvar,
}

#[derive(Default)]
struct Script {
    devices: Vec<InputDevice>,
    /// Goes up whenever microphones come or go.
    version: usize,
    connect_error: Option<String>,
    faults: HashMap<(i64, Action), String>,
    /// Opening one of these does not return before it is taken out.
    hanging: HashSet<i64>,
    streams: Vec<StageStream>,
    events: Vec<Event>,
}

/// One entry for each stream that has ever been opened.
struct StageStream {
    capture: Arc<Capture>,
    is_active: bool,
}

impl Stage {
    pub(crate) fn new(devices: Vec<InputDevice>) -> Self {
        let stage = Self::default();
        stage.script().devices = devices;
        stage
    }

    pub(crate) fn with_webcam() -> Self {
        Self::new(vec![microphone(BUILT_IN, "Built-in"), microphone(WEBCAM, "Webcam")])
    }

    pub(crate) fn ports(&self) -> RecorderPorts {
        let stage = self.clone();
        RecorderPorts {
            connect: Arc::new(move || stage.connect()),
            level: Arc::default(),
            log: Arc::new(self.clone()),
            known_devices: Arc::default(),
        }
    }

    pub(crate) fn replace_devices(&self, devices: Vec<InputDevice>) {
        let mut script = self.script();
        script.devices = devices;
        script.version += 1;
    }

    /// The next connection fails.
    pub(crate) fn refuse_connection(&self, error: &str) {
        self.script().connect_error = Some(error.to_owned());
    }

    pub(crate) fn fail(&self, device: i64, action: Action, error: &str) {
        self.script().faults.insert((device, action), error.to_owned());
    }

    pub(crate) fn repair(&self, device: i64) {
        self.script().faults.retain(|(faulty, _), _| *faulty != device);
    }

    pub(crate) fn hang(&self, device: i64) {
        self.script().hanging.insert(device);
    }

    pub(crate) fn release(&self, device: i64) {
        self.script().hanging.remove(&device);
        self.0.changed.notify_all();
    }

    /// The driver of the latest stream gives up.
    pub(crate) fn kill_stream(&self) {
        self.script().streams.last_mut().unwrap().is_active = false;
    }

    /// The driver delivers sound to the latest stream.
    pub(crate) fn play(&self, block: &[f32], has_overflowed: bool) {
        self.latest_capture().receive(block, has_overflowed, Instant::now());
    }

    pub(crate) fn latest_capture(&self) -> Arc<Capture> {
        Arc::clone(&self.script().streams.last().unwrap().capture)
    }

    pub(crate) fn take_events(&self) -> Vec<Event> {
        mem::take(&mut self.script().events)
    }

    /// Waits until `event` has happened, and takes everything up to now.
    pub(crate) fn events_until(&self, event: &Event) -> Vec<Event> {
        let is_missing = |script: &mut Script| !script.events.contains(event);
        let (mut script, wait) =
            self.0.changed.wait_timeout_while(self.script(), PATIENCE, is_missing).unwrap();
        assert!(!wait.timed_out(), "{event:?} is missing in {:?}", script.events);
        mem::take(&mut script.events)
    }

    fn script(&self) -> MutexGuard<'_, Script> {
        self.0.script.lock().unwrap()
    }

    fn note(&self, event: Event) {
        self.script().events.push(event);
        self.0.changed.notify_all();
    }

    fn connect(&self) -> Result<Box<dyn AudioHost>, String> {
        self.note(Event::Connected);
        let mut script = self.script();
        if let Some(error) = script.connect_error.take() {
            return Err(error);
        }
        let (devices, version) = (script.devices.clone(), script.version);
        Ok(Box::new(Host { stage: self.clone(), devices, version }))
    }

    /// The scripted answer of a driver.
    fn answer(&self, device: i64, action: Action) -> Result<(), String> {
        self.script().faults.get(&(device, action)).cloned().map_or(Ok(()), Err)
    }
}

impl ActivityLog for Stage {
    fn write(&self, severity: Severity, line: &str) {
        self.note(Event::Logged(severity, line.to_owned()));
    }
}

struct Host {
    stage: Stage,
    devices: Vec<InputDevice>,
    version: usize,
}

impl AudioHost for Host {
    fn input_devices(&self) -> &[InputDevice] {
        &self.devices
    }

    fn is_outdated(&self) -> bool {
        self.version != self.stage.script().version
    }

    fn open(
        &self,
        device: &InputDevice,
        sample_rate: u32,
        capture: Arc<Capture>,
    ) -> Result<Box<dyn InputStream>, String> {
        let (stage, device) = (self.stage.clone(), device.index);
        stage.note(Event::Opening(device, sample_rate));
        let is_hanging = |script: &mut Script| script.hanging.contains(&device);
        drop(stage.0.changed.wait_while(stage.script(), is_hanging).unwrap());
        stage.answer(device, Action::Open)?;
        let mut script = stage.script();
        script.streams.push(StageStream { capture, is_active: false });
        let number = script.streams.len() - 1;
        drop(script);
        Ok(Box::new(Stream { stage, device, number }))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stage.note(Event::Disconnected);
    }
}

struct Stream {
    stage: Stage,
    device: i64,
    number: usize,
}

impl Stream {
    fn set_active(&self, is_active: bool) {
        self.stage.script().streams[self.number].is_active = is_active;
    }
}

impl InputStream for Stream {
    fn start(&mut self) -> Result<(), String> {
        self.stage.note(Event::Starting(self.device));
        self.stage.answer(self.device, Action::Start)?;
        self.set_active(true);
        Ok(())
    }

    fn is_active(&self) -> bool {
        self.stage.script().streams[self.number].is_active
    }

    fn stop(&mut self) -> Result<(), String> {
        self.set_active(false);
        self.stage.note(Event::Stopping(self.device));
        self.stage.answer(self.device, Action::Stop)
    }

    fn close(self: Box<Self>) -> Result<(), String> {
        self.set_active(false);
        self.stage.note(Event::Closing(self.device));
        self.stage.answer(self.device, Action::Close)
    }
}
