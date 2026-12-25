//! The program with real threads: nothing waits for itself, and nothing gets lost between two threads.

use std::sync::Arc;
use std::thread;

use serde_json::{Value, json};
use whisper_tool::runtime::{Runtime, SystemScheduler};

use crate::runtime::dictation::INSERTED;
use crate::runtime::world::{Program, Scene};

/// Starts the program and stops it after `act`. Returns what has happened.
fn run(behaviour: Value, act: impl FnOnce(&Program)) -> Vec<String> {
    let (program, mut parts, inbox) = Scene { behaviour, ..Scene::default() }.prepare();
    parts.scheduler = Arc::new(SystemScheduler::new(program.trace.clone()));
    let session_thread = thread::spawn(move || Runtime::start(parts, inbox).run());
    act(&program);
    program.run(&json!(["tray_stop"]));
    assert_eq!(session_thread.join().unwrap(), 0);
    program.trace.take()
}

#[test]
fn stop_during_load_ends_start() {
    let endless = json!({"load_model": {"waits_for_stop": true}});
    let lines = run(endless, |program| program.trace.wait_for("engine load cpu"));
    let has = |line: &str| lines.iter().any(|other| other == line);
    assert!(has("log info EXIT         | reason=clean") && !has("keys start"), "{lines:#?}");
}

#[test]
fn a_dictation_reaches_its_window() {
    run(json!({}), |program| {
        program.trace.wait_for("print green Listening...");
        program.run(&json!(["voice_press", "voice_release"]));
        program.trace.wait_for(INSERTED);
        program.trace.wait_for(
            "popup Voice Input Ready | Text sent to the active window and copied to clipboard. \
             | Action: paste + clipboard | Heard: Привет, мир!",
        );
    });
}
