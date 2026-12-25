//! How the microphone, the recognition and all the other services behave in a test.

use std::collections::HashMap;

use serde_json::{Value, json};

/// The next answers of each function. The last one is never used up.
///
/// The names and the fields of the answers are those of the recordings:
/// - `takes`: seconds,
/// - `during`: steps that happen before the function returns,
/// - `hang`: the driver does not answer,
/// - `error` and `message`: type and text of an error,
/// - `panic`: text of a panic.
///
/// Everything else is the result.
pub(crate) struct Behaviour(HashMap<String, Vec<Value>>);

impl Behaviour {
    /// Everything works as usual, except what `deviations` says.
    pub(crate) fn new(deviations: &Value) -> Self {
        let mut behaviour = Self(HashMap::new());
        behaviour.change(&usual());
        behaviour.change(deviations);
        behaviour
    }

    /// Each entry is one answer, or a list of answers for one call after the other.
    pub(crate) fn change(&mut self, answers: &Value) {
        for (function, answers) in answers.as_object().into_iter().flatten() {
            let answers = answers.as_array().cloned().unwrap_or_else(|| vec![answers.clone()]);
            self.0.insert(function.clone(), answers);
        }
    }

    /// `null` for a function that has nothing to say.
    pub(crate) fn next(&mut self, function: &str) -> Value {
        match self.0.get_mut(function) {
            None => Value::Null,
            Some(answers) if answers.len() == 1 => answers[0].clone(),
            Some(answers) => answers.remove(0),
        }
    }
}

fn usual() -> Value {
    json!({
        "cuda_devices": 0,
        "load_model": {"takes": 1.5},
        "warm_up": {"takes": 0.25},
        "recorder_stop": {"samples": 24_000, "level": 0.05, "takes": 0.04},
        "transcribe": {
            "text": "Привет, мир!",
            "language": "ru",
            "language_probability": 0.987,
            "speech_seconds": 1.23,
            "vad_ms": 12.4,
            "detect_ms": 45.5,
            "decode_ms": 210.6,
            "takes": 0.31,
        },
        "paste_now": {"returns": true, "takes": 0.07},
        "kill": {"names": ["Revit"]},
        "focus_ensure_locked": {"level": "INFO", "line": "FOCUS_LOCK   | AUTO"},
        "focus_toggle": {"level": "INFO", "line": "FOCUS_LOCK   | ON"},
    })
}
