//! Replays recorded sessions with a microphone, step by step.

use serde_json::Value;
use tool_fixtures::{Case, document};

use super::*;
use crate::fixtures::{microphones_in, reference, replay, samples};
use crate::stage::{Action, Event, Stage};

/// Sessions that go differently on purpose. Each difference has a test of its own.
const CHANGED: &[(usize, &str)] = &[
    (5, "a cancelled idle time closes nothing any more"),
    (11, "sound that is lost outside a recording is not logged"),
    (19, "all microphones are tried, not only four"),
    (20, "all microphones are tried, not only four"),
    (23, "a replaced microphone is logged as a warning"),
    (24, "all microphones are tried, not only four"),
    (25, "all microphones are tried, not only four"),
    (27, "a replaced microphone is logged as a warning"),
    (33, "a switch waits for the end of the recording"),
    (34, "a number with two signs is a name"),
    (36, "a replaced microphone is logged as a warning"),
    (39, "a replaced microphone is logged as a warning"),
    (42, "the configuration refuses a rate that is no number"),
    (43, "the configuration refuses a rate of zero"),
];

#[test]
fn recorder_replays_recorded_sessions() {
    let tables = document(env!("CARGO_MANIFEST_DIR"), "recorder_trace")["tables"].take();
    replay("recorder_trace", CHANGED, |Case { index, input, output }| {
        let mut session = Session::new(&input, &tables);
        for (number, step) in output.as_array().unwrap().iter().enumerate() {
            session.replay(step, &format!("session {index}, step {number}"));
        }
    });
}

struct Session<'tables> {
    tables: &'tables Value,
    stage: Stage,
    recorder: Recorder,
    now: Instant,
    microphone_count: usize,
}

impl<'tables> Session<'tables> {
    fn new(input: &Value, tables: &'tables Value) -> Self {
        let config = &input["config"];
        let options = AudioOptions {
            device: reference(&config["device"]),
            sample_rate: config["sample_rate"].as_u64().unwrap() as u32,
            input_sample_rate: match config["input_sample_rate"].as_str() {
                Some("auto") => None,
                Some(number) => Some(number.parse().unwrap()),
                None => Some(config["input_sample_rate"].as_u64().unwrap() as u32),
            },
            keepalive: Duration::from_millis(config["keepalive_ms"].as_i64().unwrap().max(0) as u64),
        };
        let stage = Stage::default();
        let recorder = Recorder::new(options, stage.ports(), StopSwitch::new());
        let mut session = Self { tables, stage, recorder, now: Instant::now(), microphone_count: 0 };
        session.use_table(&input["table"]);
        session
    }

    fn use_table(&mut self, name: &Value) {
        let microphones = microphones_in(&self.tables[name.as_str().unwrap()]);
        self.microphone_count = microphones.len();
        self.stage.replace_devices(microphones);
    }

    fn replay(&mut self, step: &Value, place: &str) {
        self.perform(step, place);
        let events: Vec<_> = self.stage.take_events().into_iter().filter(is_recorded).collect();
        assert_eq!(events, self.recorded_events(step), "{place}");
        self.check_state(&step["state"], place);
    }

    fn perform(&mut self, step: &Value, place: &str) {
        match step["op"].as_str().unwrap() {
            "start" => {
                let result = self.recorder.open(self.now);
                self.recorder.record();
                assert_eq!(result.err().as_deref(), step["error"]["message"].as_str(), "{place}");
            }
            "warmup" => {
                let error = self.recorder.open(self.now).err();
                assert_eq!(error.as_deref(), step["error"]["message"].as_str(), "{place}");
            }
            "stop" => {
                let taken = self.recorder.take_recording().map(|recording| recording.samples);
                let recorded = step["output"].is_array().then(|| samples(&step["output"]));
                assert_eq!(taken, recorded, "{place}");
            }
            "describe" => {
                if let Some(microphone) = &self.recorder.microphone {
                    assert_eq!(microphone.info.description, step["output"], "{place}");
                }
            }
            "audio" => {
                let (block, has_overflowed) = (samples(&step["samples"]), !step["status"].is_null());
                self.stage.latest_capture().receive(&block, has_overflowed, self.now);
            }
            "set_device" => self.recorder.set_device(reference(&step["device"])),
            "close" => self.recorder.close(),
            "fire_timer" => self.now = self.recorder.idle_deadline().unwrap(),
            "stream_dies" => self.stage.kill_stream(),
            "fault" => self.script_faults(step),
            "use_table" => self.use_table(&step["table"]),
            // The first one has nothing to do any more. Nobody has ever used the others.
            "fire_cancelled_timer" | "snapshot" | "duration" => {}
            other => panic!("{place}: unknown step {other}"),
        }
        self.recorder.close_if_idle(self.now);
        self.recorder.settle(self.now);
    }

    fn script_faults(&self, step: &Value) {
        let device = step["device"].as_i64().unwrap();
        self.stage.repair(device);
        for (action, error) in step["fault"].as_object().unwrap() {
            let action = match action.as_str() {
                "open" => Action::Open,
                "start" => Action::Start,
                "stop" => Action::Stop,
                "close" => Action::Close,
                other => panic!("unknown action {other}"),
            };
            self.stage.fail(device, action, error.as_str().unwrap());
        }
    }

    fn recorded_events(&self, step: &Value) -> Vec<Event> {
        step["events"].as_array().unwrap().iter().filter_map(|event| self.recorded_event(event)).collect()
    }

    /// `None` for timers: the end of the idle time is a point in time now.
    fn recorded_event(&self, event: &Value) -> Option<Event> {
        let details = &event[1];
        let device = || details.as_i64().unwrap();
        Some(match event[0].as_str().unwrap() {
            "stream.open" => Event::Opening(
                details["device"].as_i64().unwrap(),
                details["samplerate"].as_u64().unwrap() as u32,
            ),
            "stream.start" => Event::Starting(device()),
            "stream.stop" => Event::Stopping(device()),
            "stream.close" => Event::Closing(device()),
            "log" => {
                let severity = if *details == "INFO" { Severity::Info } else { Severity::Warning };
                // The recorded program tried only four microphones.
                let count = format!("/{} for", self.microphone_count);
                Event::Logged(severity, event[2].as_str().unwrap().replace("/4 for", &count))
            }
            _ => return None,
        })
    }

    fn check_state(&self, state: &Value, place: &str) {
        let recorder = &self.recorder;
        assert_eq!(recorder.is_recording(), state["recording"], "{place}");
        assert_eq!(recorder.idle_deadline.is_some(), state["idle_timer_armed"], "{place}");
        let level = f64::from(recorder.ports.level.get());
        assert!((level - state["level"].as_f64().unwrap()).abs() < 1e-6, "{place}: level {level}");

        let microphone = recorder.microphone.as_ref();
        assert_eq!(microphone.is_some(), state["stream_open"], "{place}");
        if let Some(microphone) = microphone {
            assert_eq!(microphone.sample_rate, state["stream_rate"], "{place}");
            assert_eq!(microphone.info.label, state["label"], "{place}");
        }
    }
}

/// The recorded program connected once, before the first step.
fn is_recorded(event: &Event) -> bool {
    !matches!(event, Event::Connected | Event::Disconnected)
}
