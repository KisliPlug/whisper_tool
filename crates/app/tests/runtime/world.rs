//! Everything around the program, made up: the test decides what happens and when.

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use tool_core::config::{self, Settings};
use tool_core::hotkey_event::{Edge, HotkeyEvent};
use tool_core::screen::ScreenActivity;
use tool_core::speech::{EngineEvent, EngineListener};
use tool_core::tray::{MicrophoneChoice, TrayCommand};
use whisper_tool::console::BannerFacts;
use whisper_tool::dictation::{Feedback, Stopwatch};
use whisper_tool::runtime::platform::{KeyListener, MicrophoneChange};
use whisper_tool::runtime::{
    AfterFailedStart, Inbox, Parts, ProgramFacts, Requests, Runtime, StopReason, inbox,
};

use crate::runtime::behaviour::Behaviour;
use crate::runtime::fakes::Fake;
use crate::runtime::time::ManualScheduler;
use crate::runtime::trace::Trace;

/// The number of the first key. It is not zero, so that the program cannot get away with counting itself.
pub(crate) const FIRST_KEY: usize = 100;

/// The window that is in front, until a test says something else.
pub(crate) const FIRST_WINDOW: isize = 7;

/// What the keys are called in the steps of a test, by the order in which the program binds them.
const KEY_STEPS: [(&str, usize, Edge); 8] = [
    ("voice_press", 0, Edge::Press),
    ("voice_release", 0, Edge::Release),
    ("command_press", 1, Edge::Press),
    ("command_release", 1, Edge::Release),
    ("focus_tap", 2, Edge::Tap),
    ("video_tap", 3, Edge::Tap),
    ("screenshot_tap", 4, Edge::Tap),
    ("editor_tap", 5, Edge::Tap),
];

/// What there is before the program starts.
pub(crate) struct Scene {
    /// Content of `config.yaml`.
    pub(crate) config: Value,
    /// How the services differ from those that always work.
    pub(crate) behaviour: Value,
    /// Content of the file with the microphone that somebody has chosen.
    pub(crate) chosen_microphone: Option<String>,
    pub(crate) after_failed_start: AfterFailedStart,
    pub(crate) is_restarted: bool,
    /// Is called with the path of the stop file.
    pub(crate) before: fn(&Path),
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            config: json!({}),
            behaviour: json!({}),
            chosen_microphone: None,
            after_failed_start: AfterFailedStart::Wait,
            is_restarted: false,
            before: |_| {},
        }
    }
}

impl Scene {
    /// Starts the program and lets it get ready.
    pub(crate) fn start(self) -> Program {
        let (program, parts, inbox) = self.prepare();
        let runtime = Runtime::start(parts, inbox);
        *program.runtime.lock().unwrap() = Some(runtime);
        program.settle();
        program
    }

    /// For tests that start the program themselves.
    pub(crate) fn prepare(self) -> (Program, Parts, Inbox) {
        let folder = tempfile::tempdir().unwrap();
        let stop_file = folder.path().join("state").join("whisper.shutdown");
        (self.before)(&stop_file);
        let settings = settings(folder.path(), &self.config);
        let (requests, inbox) = inbox();
        let trace = Arc::new(Trace::default());
        let world = Arc::new(World {
            scheduler: Arc::new(ManualScheduler::new(Arc::clone(&trace))),
            trace,
            requests,
            behaviour: Mutex::new(Behaviour::new(&self.behaviour)),
            state: Mutex::new(State {
                microphone_file: self.chosen_microphone.clone(),
                front_window: FIRST_WINDOW,
                ..State::default()
            }),
            stop_file,
            runtime: Mutex::default(),
            exit_code: OnceLock::new(),
        });
        let parts = self.parts(settings, &world);
        (Program { world, _folder: folder }, parts, inbox)
    }

    fn parts(self, settings: Result<Settings, String>, world: &Arc<World>) -> Parts {
        let trace = &world.trace;
        let banner = Arc::clone(trace);
        let show_banner = move |facts: &BannerFacts<'_>| {
            banner.add(format!("banner {}", facts.device.name()));
            banner.add(format!("banner microphone {}", facts.microphone));
        };
        Parts {
            program: ProgramFacts {
                version: "1.2.3".to_owned(),
                system: "Windows 11".to_owned(),
                backend: "windows".to_owned(),
                arguments: ["whisper-tool.exe", "--config", r"C:\whisper\config.yaml"]
                    .map(str::to_owned)
                    .into(),
                process_id: 4321,
                is_restarted: self.is_restarted,
                after_failed_start: self.after_failed_start,
            },
            settings,
            stop_file: world.stop_file.clone(),
            feedback: Feedback {
                log: trace.clone(),
                console: trace.clone(),
                notifier: trace.clone(),
                cues: trace.clone(),
            },
            program_log: trace.clone(),
            indicator: trace.clone(),
            tray: trace.clone(),
            show_banner: Box::new(show_banner),
            platform: Arc::new(Fake(Arc::clone(world))),
            scheduler: world.scheduler.clone(),
        }
    }
}

/// The program reads YAML, and every JSON text is one.
fn settings(folder: &Path, config: &Value) -> Result<Settings, String> {
    let path = folder.join("config.yaml");
    fs::write(&path, format!("{config:#}")).unwrap();
    config::load(&path).map_err(|error| error.to_string())
}

/// A program that has been started, together with its world.
pub(crate) struct Program {
    world: Arc<World>,
    /// Is deleted at the end of the test. The world could not do that, because the program keeps it alive.
    _folder: TempDir,
}

impl Program {
    /// A program with the usual configuration that waits for a key. Its trace is empty.
    ///
    /// The start was as usual, too. `behaviour` counts from now on.
    pub(crate) fn ready(behaviour: &Value) -> Self {
        let program = Scene::default().start();
        program.trace.take();
        program.behaviour().change(behaviour);
        program
    }
}

impl Deref for Program {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

/// Belongs to the test, to the program and to all fakes at the same time.
pub(crate) struct World {
    pub(crate) trace: Arc<Trace>,
    pub(crate) scheduler: Arc<ManualScheduler>,
    pub(crate) requests: Requests,
    behaviour: Mutex<Behaviour>,
    state: Mutex<State>,
    stop_file: PathBuf,
    /// `None` before the start and after the end.
    runtime: Mutex<Option<Runtime>>,
    exit_code: OnceLock<u8>,
}

/// What the fakes remember.
#[derive(Default)]
pub(crate) struct State {
    pub(crate) keys: Vec<String>,
    /// `None` when nobody listens to the keys.
    pub(crate) key_listener: Option<KeyListener>,
    /// The window that the user works in.
    pub(crate) front_window: isize,
    /// What the microphone is called as long as it has never been opened.
    pub(crate) microphone_name: String,
    /// Its own name, which is known since it has been opened.
    pub(crate) opened_microphone: Option<String>,
    pub(crate) microphone_file: Option<String>,
    /// What the program has read out of the file.
    pub(crate) last_change: Option<MicrophoneChange>,
    pub(crate) screen_activity: ScreenActivity,
    pub(crate) engine_listener: Option<EngineListener>,
}

/// An error of a service.
pub(crate) struct Fault {
    pub(crate) kind: String,
    pub(crate) message: String,
}

impl World {
    /// Lets one thing happen after the other. A step is a name, or a list of a name and a value:
    /// `["voice_press", ["advance_clock", 1.0], "voice_release"]`.
    ///
    /// Everything that follows from a step happens before the next one.
    pub(crate) fn run(&self, steps: &Value) {
        for step in steps.as_array().into_iter().flatten() {
            let (name, value) = match step.as_array().map(Vec::as_slice) {
                Some([name, value]) => (name, value),
                _ => (step, &Value::Null),
            };
            self.act(name.as_str().expect("the name of a step"), value);
            self.settle();
        }
    }

    fn act(&self, name: &str, value: &Value) {
        if let Some((_, key, edge)) = KEY_STEPS.iter().find(|(step, ..)| *step == name) {
            return self.send_key(HotkeyEvent { binding: FIRST_KEY + key, edge: *edge });
        }
        match name {
            "advance_clock" => self.advance(seconds(value)),
            "tick" => self.scheduler.hurry("stop-file"),
            "create_sentinel" => self.create_stop_file(),
            // A folder with the name of the file cannot be deleted like a file, as if somebody had it open.
            "sentinel_unlink_fails_once" => fs::create_dir(&self.stop_file).unwrap(),
            "sentinel_state" => {
                let state = if self.stop_file.exists() { "there" } else { "gone" };
                self.trace.add(format!("stop file is {state}"));
            }
            "write_override" => self.state().microphone_file = value.as_str().map(str::to_owned),
            "delete_override" => self.state().microphone_file = None,
            "tray_stop" => self.requests.tray(TrayCommand::Stop),
            "tray_restart" => self.requests.tray(TrayCommand::Restart),
            "choose_microphone" => self.requests.tray(TrayCommand::ChooseMicrophone(microphone(value))),
            "refresh_microphones" => self.requests.tray(TrayCommand::RefreshMicrophones),
            "raise" if value["error"] == "KeyboardInterrupt" => self.requests.stop(StopReason::Interrupted),
            "windows_fail" => self.requests.stop(StopReason::WindowsFailed),
            "video_saved" => self.state().screen_activity = ScreenActivity::default(),
            "rename_microphone" => self.rename_microphone(value.as_str().unwrap()),
            // The thread behind the keys has ended.
            "raise" => drop(self.state().key_listener.take()),
            "front_window" => self.state().front_window = value.as_i64().unwrap().try_into().unwrap(),
            "hold" => self.scheduler.hold(value.as_str().unwrap()),
            "run_deferred" => self.scheduler.release("dictation"),
            "note" => self.trace.add(value.as_str().unwrap()),
            _ => panic!("unknown step: {name}"),
        }
    }

    /// Nothing happens when nobody listens.
    fn send_key(&self, event: HotkeyEvent) {
        if let Some(listener) = &mut self.state().key_listener {
            listener(event);
        }
    }

    fn create_stop_file(&self) {
        if !self.stop_file.exists() {
            fs::write(&self.stop_file, "").unwrap();
        }
    }

    pub(crate) fn tell_engine_news(&self, event: EngineEvent) {
        let listener = self.state().engine_listener.clone().expect("the recognition has been started");
        listener(event);
        self.settle();
    }

    /// Everything that can happen now happens.
    pub(crate) fn settle(&self) {
        self.advance(Duration::ZERO);
    }

    /// Lets time pass, with everything that is planned for it.
    pub(crate) fn advance(&self, duration: Duration) {
        let end = self.scheduler.elapsed() + duration;
        loop {
            self.handle_messages();
            if !self.scheduler.run_next(end) {
                return self.scheduler.wait_until(end);
            }
        }
    }

    fn handle_messages(&self) {
        // Locked while the program itself has called a fake. It takes its messages when it is done.
        let Ok(mut runtime) = self.runtime.try_lock() else { return };
        if let Some(code) = runtime.as_mut().and_then(Runtime::handle_waiting) {
            self.exit_code.set(code).expect("a program ends once");
            *runtime = None;
        }
    }

    /// `None` while the program runs.
    pub(crate) fn exit_code(&self) -> Option<u8> {
        self.exit_code.get().copied()
    }

    /// Lets time pass until the program has ended.
    pub(crate) fn time_until_exit(&self) -> Duration {
        let begin = self.scheduler.elapsed();
        while self.exit_code().is_none() {
            assert!(self.scheduler.elapsed() < begin + Duration::from_secs(60), "the program does not end");
            self.advance(Duration::from_millis(100));
        }
        self.scheduler.elapsed() - begin
    }

    /// Behaves as the test wants: takes time, lets other things happen meanwhile, or fails.
    pub(crate) fn call(&self, function: &str) -> Result<Value, Fault> {
        let answer = self.behaviour().next(function);
        self.scheduler.spend(seconds(&answer["takes"]));
        self.run(&answer["during"]);
        if let Some(reason) = answer["panic"].as_str() {
            panic!("{reason}");
        }
        match answer["error"].as_str() {
            None => Ok(answer),
            // That is no error of the function: somebody has pressed Ctrl+C.
            Some("KeyboardInterrupt") => {
                self.run(&json!([["raise", answer]]));
                Ok(answer)
            }
            Some(kind) => {
                let message = answer["message"].as_str().unwrap_or_default().to_owned();
                Err(Fault { kind: kind.to_owned(), message })
            }
        }
    }

    /// As if somebody else had chosen this one.
    fn rename_microphone(&self, name: &str) {
        let mut state = self.state();
        state.microphone_name = name.to_owned();
        state.opened_microphone = None;
    }

    /// As if the microphone had never been opened.
    pub(crate) fn forget_microphone(&self) {
        self.state().opened_microphone = None;
    }

    pub(crate) fn behaviour(&self) -> MutexGuard<'_, Behaviour> {
        self.behaviour.lock().unwrap()
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// `null` is the one of the configuration.
fn microphone(value: &Value) -> MicrophoneChoice {
    match value.as_str() {
        None => MicrophoneChoice::FromConfig,
        Some("system default") => MicrophoneChoice::SystemDefault,
        Some(name) => MicrophoneChoice::Named(name.to_owned()),
    }
}

fn seconds(value: &Value) -> Duration {
    Duration::from_secs_f64(value.as_f64().unwrap_or_default())
}
