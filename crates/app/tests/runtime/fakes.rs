//! The services that the program works with. Each call leaves a line in the trace and then behaves as the
//! test wants.

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{io, iter};

use serde_json::Value;
use tool_core::activity_log::Severity;
use tool_core::audio_input::{AudioError, AudioInput, InputDevice, InputInfo, Recording, StartError};
use tool_core::clipboard::Clipboard;
use tool_core::config::Settings;
use tool_core::device_reference::DeviceReference;
use tool_core::focus_guard::{FocusGuard, FocusReport};
use tool_core::hotkey_event::Mode;
use tool_core::insertion::{InsertOutcome, NotSent, TextOutput, WindowId};
use tool_core::process_target::{ProcessKiller, ProcessTarget};
use tool_core::screen::{ExportsAtExit, ScreenActivity, ScreenCommand, ScreenControl, ScreenError};
use tool_core::speech::{
    Device, EngineEvent, EngineLauncher, EngineListener, LanguageRequest, LoadReport, LoadedEngine,
    RecognitionError, SpeechEngine, SpeechRecognizer, StartFailure, Timings, Transcript,
};
use tool_core::stop_switch::StopSwitch;
use tool_core::text::collapse_spaces;
use whisper_tool::dictation::Stopwatch;
use whisper_tool::runtime::platform::{
    EndCall, KeyListener, KeySource, MicrophoneChange, MicrophoneFile, Platform,
};

use crate::runtime::recorded::popup;
use crate::runtime::trace::word;
use crate::runtime::world::{FIRST_KEY, Fault, World};

/// The label and the description of the microphone that is always the one that opens in the end.
const OPENED_LABEL: &str = "Mic (HP 320 FHD Webcam) · MME";
const OPENED_DESCRIPTION: &str =
    "Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 output_sr=16000";

/// All ports at once.
#[derive(Clone)]
pub(crate) struct Fake(pub(crate) Arc<World>);

impl Deref for Fake {
    type Target = World;

    fn deref(&self) -> &World {
        &self.0
    }
}

impl Fake {
    /// Ends a service. No such call can answer with an error, so what fails here panics.
    fn end(&self, line: &str, function: &str) {
        self.trace.add(line);
        if let Err(fault) = self.call(function) {
            panic!("{}", fault.message);
        }
    }
}

fn io_error(fault: Fault) -> io::Error {
    io::Error::other(fault.message)
}

impl Platform for Fake {
    fn keys(&self, _: &Settings) -> Box<dyn KeySource> {
        Box::new(self.clone())
    }

    fn text_output(&self, _: &Settings) -> Result<Arc<dyn TextOutput>, String> {
        self.call("inserter_new").map_err(|fault| fault.message)?;
        Ok(Arc::new(self.clone()))
    }

    fn clipboard(&self) -> Arc<dyn Clipboard> {
        Arc::new(self.clone())
    }

    fn focus_guard(&self) -> Box<dyn FocusGuard> {
        Box::new(self.clone())
    }

    fn process_killer(&self) -> Arc<dyn ProcessKiller> {
        Arc::new(self.clone())
    }

    fn microphone_file(&self) -> Box<dyn MicrophoneFile> {
        self.state().last_change = None;
        Box::new(self.clone())
    }

    fn audio(&self, _: &Settings, device: DeviceReference) -> Arc<dyn AudioInput> {
        let name = reference_text(&device);
        self.trace.add(format!("audio new {name}"));
        self.state().microphone_name = name;
        Arc::new(self.clone())
    }

    fn engine_launcher(&self, settings: &Settings) -> Result<Box<dyn EngineLauncher>, StartFailure> {
        let is_card_wanted = settings.device != "cpu";
        Ok(Box::new(Launcher { fake: self.clone(), model: settings.model_size.clone(), is_card_wanted }))
    }

    fn screen(&self, _: &Settings) -> Result<Arc<dyn ScreenControl>, ScreenError> {
        self.trace.add("screen start");
        self.call("screen_start").map_err(|fault| ScreenError::new(fault.message))?;
        Ok(Arc::new(self.clone()))
    }

    fn endpoint_monitor(&self, _: &Settings) -> io::Result<EndCall> {
        self.trace.add("monitor start");
        self.call("monitor_start").map_err(io_error)?;
        let fake = self.clone();
        Ok(Box::new(move || fake.end("monitor stop", "monitor_stop")))
    }

    fn restart(&self) -> io::Result<()> {
        self.trace.add("restart");
        self.call("restart").map(drop).map_err(io_error)
    }
}

impl KeySource for Fake {
    fn bind(&mut self, key: &str, mode: Mode) -> Result<usize, String> {
        let mut state = self.state();
        if state.keys.iter().any(|other| other == key) {
            return Err(format!("Hotkey conflict: '{key}' is already bound to '{key}' (mode=hold)"));
        }
        self.trace.add(format!("keys bind {key} {}", word(mode)));
        state.keys.push(key.to_owned());
        Ok(FIRST_KEY + state.keys.len() - 1)
    }

    fn start(self: Box<Self>, listener: KeyListener) -> Result<EndCall, String> {
        self.trace.add("keys start");
        self.call("hotkeys_start").map_err(|fault| fault.message)?;
        self.state().key_listener = Some(listener);
        Ok(Box::new(move || {
            self.state().key_listener = None;
            self.end("keys stop", "hotkeys_stop");
        }))
    }
}

impl TextOutput for Fake {
    fn capture_target(&self) -> Option<WindowId> {
        self.trace.add("output capture target");
        Some(WindowId(self.state().front_window))
    }

    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome {
        let WindowId(window) = target.expect("a window was in front");
        self.trace.add(format!("output insert {text:?} into window {window}"));
        match self.call("paste_now") {
            Ok(answer) if answer["returns"] == true => InsertOutcome::Sent,
            Ok(_) => InsertOutcome::CopiedOnly(NotSent::TargetLost),
            Err(fault) => InsertOutcome::Failed(fault.message),
        }
    }

    fn stop(&self) {
        self.end("output stop", "inserter_shutdown");
    }
}

impl Clipboard for Fake {
    fn set_text(&self, text: &str) -> io::Result<()> {
        self.trace.add(format!("clipboard set {text:?}"));
        self.call("clipboard_copy").map(drop).map_err(io_error)
    }

    fn set_files(&self, _: &[PathBuf]) -> io::Result<()> {
        panic!("a dictation copies no files");
    }
}

impl ProcessKiller for Fake {
    fn kill_matching(&self, target: &ProcessTarget) -> io::Result<Vec<String>> {
        self.trace.add(format!("kill {}", target.as_str()));
        let answer = self.call("kill").map_err(io_error)?;
        let names = answer["names"].as_array().into_iter().flatten();
        Ok(names.map(|name| name.as_str().unwrap().to_owned()).collect())
    }
}

impl FocusGuard for Fake {
    fn enable(&self) -> FocusReport {
        self.trace.add("focus enable");
        self.focus_report("focus_ensure_locked").expect("something to report")
    }

    fn toggle(&self) -> FocusReport {
        self.trace.add("focus toggle");
        self.focus_report("focus_toggle").expect("something to report")
    }

    fn restore(&self) -> Option<FocusReport> {
        let report = self.focus_report("focus_restore")?;
        self.trace.add("focus restore");
        Some(report)
    }
}

impl Fake {
    /// `None` when the test says nothing about the call.
    fn focus_report(&self, function: &str) -> Option<FocusReport> {
        let answer = self.call(function).unwrap_or_else(|fault| panic!("{}", fault.message));
        Some(FocusReport {
            log_line: answer["line"].as_str()?.to_owned(),
            severity: if answer["level"] == "ERROR" { Severity::Error } else { Severity::Info },
            notification: answer["popup"].is_object().then(|| popup(&answer["popup"])),
        })
    }
}

impl MicrophoneFile for Fake {
    fn poll_change(&mut self) -> io::Result<Option<MicrophoneChange>> {
        self.call("override_read").map_err(io_error)?;
        let mut state = self.state();
        let content = state.microphone_file.as_deref().map(collapse_spaces);
        let change = MicrophoneChange { microphone: content.filter(|name| !name.is_empty()) };
        let is_news = state.last_change.as_ref() != Some(&change);
        state.last_change = Some(change.clone());
        Ok(is_news.then_some(change))
    }

    fn write(&self, microphone: &str) -> io::Result<()> {
        self.trace.add(format!("file write {microphone}"));
        self.call("override_write").map_err(io_error)?;
        self.state().microphone_file = Some(microphone.to_owned());
        Ok(())
    }

    fn clear(&self) -> io::Result<()> {
        self.trace.add("file clear");
        self.call("override_delete").map_err(io_error)?;
        self.state().microphone_file = None;
        Ok(())
    }
}

/// What the user calls a microphone.
fn reference_text(device: &DeviceReference) -> String {
    match device {
        DeviceReference::SystemDefault => "system default".to_owned(),
        DeviceReference::Index(index) => index.to_string(),
        DeviceReference::Name(name) => name.clone(),
    }
}

/// The microphones of the computer on which the recordings were made.
fn devices() -> Vec<InputDevice> {
    let devices = [
        ("Microsoft Sound Mapper - Input", "MME"),
        ("Mic (Realtek USB Audio)", "MME"),
        ("Mic (HP 320 FHD Webcam)", "MME"),
        ("Mic (HP 320 FHD Webcam)", "Windows DirectSound"),
    ];
    let device = |(index, (name, host_api)): (i64, (&str, &str))| InputDevice {
        index,
        name: name.to_owned(),
        host_api: host_api.to_owned(),
        channels: 2,
        default_sample_rate: 44_100.0,
        is_default: index == 1,
    };
    (0..).zip(devices).map(device).collect()
}

impl AudioInput for Fake {
    fn start(&self) -> Result<InputInfo, StartError> {
        self.trace.add("audio start");
        self.open("recorder_start", Duration::from_secs(3))
    }

    fn warm_up(&self) -> Result<InputInfo, StartError> {
        self.trace.add("audio warm up");
        self.open("recorder_warmup", Duration::from_secs(5))
    }

    fn stop(&self) -> Result<Option<Recording>, AudioError> {
        self.trace.add("audio stop");
        self.call("recorder_stop").map(|answer| recording(&answer)).map_err(|fault| AudioError(fault.message))
    }

    fn set_device(&self, device: DeviceReference) -> Result<(), AudioError> {
        self.trace.add(format!("audio use {}", reference_text(&device)));
        self.call("recorder_set_device").map_err(|fault| AudioError(fault.message))?;
        let known = devices().into_iter().find(|known| known.matches(&device));
        let label = known.map(|InputDevice { name, host_api, .. }| format!("{name} · {host_api}"));
        let mut state = self.state();
        state.microphone_name = label.unwrap_or_else(|| reference_text(&device));
        state.opened_microphone = None;
        Ok(())
    }

    fn device_label(&self) -> String {
        let state = self.state();
        state.opened_microphone.as_ref().unwrap_or(&state.microphone_name).clone()
    }

    fn devices(&self) -> Result<Vec<InputDevice>, AudioError> {
        self.call("devices").map(|_| devices()).map_err(|fault| AudioError(fault.message))
    }

    fn close(&self) {
        self.end("audio close", "recorder_close");
    }
}

impl Fake {
    /// Like the real service, this one remembers the name only when nobody has chosen another microphone in
    /// the meantime.
    fn open(&self, function: &str, patience: Duration) -> Result<InputInfo, StartError> {
        let wish = self.state().microphone_name.clone();
        let opened = self.ask_driver(function, patience);
        let mut state = self.state();
        if state.microphone_name == wish {
            state.opened_microphone = opened.as_ref().ok().map(|info| info.label.clone());
        }
        opened
    }

    fn ask_driver(&self, function: &str, patience: Duration) -> Result<InputInfo, StartError> {
        let answer = self.call(function).map_err(|fault| StartError::Failed(fault.message))?;
        if answer["hang"] == true {
            self.scheduler.spend(patience);
            return Err(StartError::TimedOut);
        }
        Ok(InputInfo { label: OPENED_LABEL.to_owned(), description: OPENED_DESCRIPTION.to_owned() })
    }
}

/// All samples have the same `level`, only the first one is `peak` if there is one. `None` without `samples`.
fn recording(answer: &Value) -> Option<Recording> {
    let count = answer["samples"].as_u64()?.try_into().expect("a small number");
    let level = answer["level"].as_f64()? as f32;
    let first = answer["peak"].as_f64().map_or(level, |peak| peak as f32);
    let samples: Vec<_> = iter::once(first).chain(iter::repeat(level)).take(count).collect();
    let energy: f64 = samples.iter().map(|sample| f64::from(*sample).powi(2)).sum();
    Some(Recording {
        rms: (energy / count as f64).sqrt(),
        peak: samples.iter().map(|sample| f64::from(sample.abs())).fold(0.0, f64::max),
        samples,
        sample_rate: 16_000,
        input: OPENED_DESCRIPTION.to_owned(),
    })
}

/// Loads the model on the graphics card if there is one and it works, and else on the processor.
struct Launcher {
    fake: Fake,
    model: String,
    is_card_wanted: bool,
}

impl EngineLauncher for Launcher {
    fn launch(&self, stop: &StopSwitch, listener: EngineListener) -> Result<LoadedEngine, StartFailure> {
        self.fake.state().engine_listener = Some(Arc::clone(&listener));
        let has_card = self.fake.behaviour().next("cuda_devices") != 0;
        if has_card && self.is_card_wanted {
            match self.load(Device::Cuda, stop, &listener) {
                Err(StartFailure::Failed(reason)) => listener(EngineEvent::Fallback { reason }),
                result => return result,
            }
        }
        self.load(Device::Cpu, stop, &listener)
    }
}

impl Launcher {
    fn load(
        &self,
        device: Device,
        stop: &StopSwitch,
        listener: &EngineListener,
    ) -> Result<LoadedEngine, StartFailure> {
        self.fake.trace.add(format!("engine load {}", device.name()));
        let compute = if device == Device::Cuda { "float16" } else { "int8" }.to_owned();
        let model = self.model.clone();
        listener(EngineEvent::Loading { model: model.clone(), device, compute: compute.clone() });
        let load = self.time_of("load_model", stop)?;
        let warm_up = self.time_of("warm_up", stop)?;
        let report = LoadReport { model, device, compute, load, warm_up };
        Ok(LoadedEngine { engine: Arc::new(self.fake.clone()), report })
    }

    fn time_of(&self, function: &str, stop: &StopSwitch) -> Result<Duration, StartFailure> {
        let begin = self.fake.scheduler.elapsed();
        let result = self.fake.call(function);
        if result.as_ref().is_ok_and(|answer| answer["waits_for_stop"] == true) {
            wait_for(stop);
        }
        if stop.is_stopped() {
            return Err(StartFailure::Stopped);
        }
        match result {
            Ok(_) => Ok(self.fake.scheduler.elapsed() - begin),
            Err(Fault { kind, message }) if kind == "ValueError" => Err(StartFailure::Invalid(message)),
            Err(fault) => Err(StartFailure::Failed(fault.message)),
        }
    }
}

/// Blocks the thread, like a model that is being loaded. Only for tests with real threads.
fn wait_for(stop: &StopSwitch) {
    let (end, waiting) = mpsc::channel::<()>();
    stop.on_stop(move || drop(end));
    // Ends with an error, because nothing is ever sent.
    let _ = waiting.recv();
}

impl SpeechRecognizer for Fake {
    fn transcribe(
        &self,
        samples: &[f32],
        language: &LanguageRequest,
    ) -> Result<Transcript, RecognitionError> {
        let language = match language {
            LanguageRequest::Configured => "configured",
            LanguageRequest::Automatic => "auto",
            LanguageRequest::Forced(language) => language.as_str(),
        };
        self.trace.add(format!("engine transcribe {} samples, {language}", samples.len()));
        let answer = self.call("transcribe").map_err(|fault| RecognitionError(fault.message))?;
        let number = |key: &str| answer[key].as_f64().unwrap_or_default();
        Ok(Transcript {
            text: answer["text"].as_str().unwrap_or_default().to_owned(),
            language: answer["language"].as_str().map(str::to_owned),
            probability: answer["language_probability"].as_f64(),
            speech_seconds: number("speech_seconds"),
            timings: Timings {
                silence_cutting: number("vad_ms"),
                language_detection: number("detect_ms"),
                decoding: number("decode_ms"),
            },
        })
    }
}

impl SpeechEngine for Fake {
    fn stop(&self) {
        self.end("engine stop", "engine_stop");
    }
}

impl ScreenControl for Fake {
    fn send(&self, command: ScreenCommand) {
        self.trace.add(format!("screen send {command:?}"));
    }

    fn activity(&self) -> ScreenActivity {
        self.state().screen_activity
    }

    fn stop(&self, exports: ExportsAtExit) {
        self.end(&format!("screen stop {exports:?}"), "screen_stop");
        self.state().screen_activity = ScreenActivity::default();
    }
}
