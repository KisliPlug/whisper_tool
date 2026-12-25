//! A measurement of another program. This file is that program too.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::env;
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::{Value, json};
use tool_fixtures::harness;
use tool_measure::corpus::{Category, Clip};
use tool_measure::recognizer::{Facts, OtherProgram, Recognizer};

fn main() -> ExitCode {
    harness::run(&[("another_program_is_measured", another_program_is_measured)], answer)
}

fn another_program_is_measured() {
    let program = env::current_exe().unwrap();
    let mut program = OtherProgram::start(program.as_os_str(), &[]).unwrap();

    assert_eq!(program.transcribe(&clip(Category::En, "first.wav")), Ok("first.wav as f21".to_owned()));
    assert_eq!(
        program.transcribe(&clip(Category::Command, "second.wav")),
        Ok("second.wav as f19".to_owned())
    );
    let facts = Facts { engine: Some("stand-in".to_owned()), device: Some("cpu".to_owned()), load_ms: 12.0 };
    assert_eq!(program.facts(), facts);
    let failure = program.transcribe(&clip(Category::En, "broken.wav"));
    assert_eq!(failure, Err("broken.wav: cannot be read".to_owned()));
    assert!(program.transcribe(&clip(Category::En, "end.wav")).is_err(), "the program has ended");
}

fn clip(category: Category, audio: &str) -> Clip {
    Clip {
        id: audio.to_owned(),
        audio: PathBuf::from(audio),
        category,
        reference: "Text".to_owned(),
        expected_target: None,
        terms: vec![],
    }
}

fn answer() {
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let (file, mode) = (request["wav"].as_str().unwrap(), request["mode"].as_str().unwrap());
        let answer = match file {
            "end.wav" => return,
            "broken.wav" => json!({"status": "error", "error": "cannot be read"}),
            _ => json!({
                "status": "ok", "text": format!("{file} as {mode}"),
                "model_load_ms": 12, "engine": "stand-in", "backend": "cpu",
            }),
        };
        println!("{answer}");
    }
}
