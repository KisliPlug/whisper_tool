//! The one thread that talks to the audio drivers, because their libraries are tied to it.

use std::convert::Infallible;
use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use tool_core::audio_input::{InputDevice, InputInfo, Recording};
use tool_core::device_reference::DeviceReference;
use tool_core::stop_switch::StopSwitch;

use crate::recorder::{AudioOptions, Recorder, RecorderPorts};

/// The errors are texts for the log and for the user.
pub(super) enum Command {
    Start(Sender<Result<InputInfo, String>>),
    WarmUp(Sender<Result<InputInfo, String>>),
    Stop(Sender<Option<Recording>>),
    SetDevice(DeviceReference),
    ListDevices(Sender<Result<Vec<InputDevice>, String>>),
}

pub(super) struct AudioThread {
    id: ThreadId,
    commands: Sender<Command>,
    dismissal: StopSwitch,
    ended: Receiver<Infallible>,
}

impl AudioThread {
    pub(super) fn spawn(options: AudioOptions, ports: RecorderPorts) -> io::Result<Self> {
        let (commands, received_commands) = mpsc::channel();
        let (end, ended) = mpsc::channel();
        let dismissal = StopSwitch::new();
        let recorder_dismissal = dismissal.clone();
        let handle = thread::Builder::new().name("audio".to_owned()).spawn(move || {
            // Dropped after the recorder, also in a panic. That breaks the channel.
            let _end = end;
            // Made here, because it cannot move to another thread.
            let recorder = Recorder::new(options, ports, recorder_dismissal.clone());
            work(recorder, &received_commands, &recorder_dismissal);
        })?;
        Ok(Self { id: handle.thread().id(), commands, dismissal, ended })
    }

    pub(super) fn id(&self) -> ThreadId {
        self.id
    }

    pub(super) fn send(&self, command: Command) {
        // Only a crashed thread refuses a command. Whoever waits for the answer notices that.
        let _ = self.commands.send(command);
    }

    /// Lets the thread close its microphone and end, as soon as the driver allows it.
    pub(super) fn dismiss(self) -> DismissedThread {
        self.dismissal.stop();
        DismissedThread { ended: self.ended }
    }
}

/// A thread that is still busy with its last command.
pub(super) struct DismissedThread {
    /// Nothing ever comes through this channel. It breaks when the thread ends.
    ended: Receiver<Infallible>,
}

impl DismissedThread {
    pub(super) fn has_ended(&self) -> bool {
        matches!(self.ended.try_recv(), Err(TryRecvError::Disconnected))
    }

    /// Whether the thread has ended within the time.
    pub(super) fn wait(&self, limit: Duration) -> bool {
        matches!(self.ended.recv_timeout(limit), Err(RecvTimeoutError::Disconnected))
    }
}

fn work(mut recorder: Recorder, commands: &Receiver<Command>, dismissal: &StopSwitch) {
    loop {
        match receive(commands, recorder.idle_deadline()) {
            Ok(command) if !dismissal.is_stopped() => {
                execute(command, &mut recorder);
                recorder.settle(Instant::now());
            }
            Err(RecvTimeoutError::Timeout) => recorder.close_if_idle(Instant::now()),
            Ok(_) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    recorder.close();
}

fn receive(commands: &Receiver<Command>, deadline: Option<Instant>) -> Result<Command, RecvTimeoutError> {
    match deadline {
        Some(deadline) => commands.recv_timeout(deadline.saturating_duration_since(Instant::now())),
        None => Ok(commands.recv()?),
    }
}

/// Nobody hears the answer when the caller has lost patience. The microphone is closed soon after that.
fn execute(command: Command, recorder: &mut Recorder) {
    match command {
        Command::Start(answer) => {
            let opened = recorder.open(Instant::now());
            recorder.record();
            let _ = answer.send(opened);
        }
        Command::WarmUp(answer) => {
            let _ = answer.send(recorder.open(Instant::now()));
        }
        Command::Stop(answer) => {
            let _ = answer.send(recorder.take_recording());
        }
        Command::SetDevice(device) => recorder.set_device(device),
        Command::ListDevices(answer) => {
            let _ = answer.send(recorder.devices(Instant::now()));
        }
    }
}
