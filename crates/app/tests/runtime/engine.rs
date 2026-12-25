//! What the user learns about the recognition while the program runs.

use std::time::Duration;

use serde_json::json;
use tool_core::speech::{Device, EngineEvent, LoadReport};

use crate::runtime::dictation::{INSERTED, PRESSED};
use crate::runtime::world::{Program, Scene};

fn crash() -> EngineEvent {
    EngineEvent::Crashed { reason: "exit code 3".to_owned() }
}

fn restart() -> EngineEvent {
    EngineEvent::Restarted(LoadReport {
        model: "medium".to_owned(),
        device: Device::Cpu,
        compute: "int8".to_owned(),
        load: Duration::from_millis(1200),
        warm_up: Duration::from_millis(340),
    })
}

fn end_of_patience() -> EngineEvent {
    EngineEvent::GaveUp { reason: "exit code 3".to_owned() }
}

#[test]
fn engine_crash_reports_and_restarts() {
    let program = Program::ready(&json!({}));
    program.tell_engine_news(crash());
    program.tell_engine_news(restart());
    let expected = [
        "log error MODEL_ERROR  | exit code 3; restarting",
        "print red Recognition failed: exit code 3; restarting.",
        "balloon warning Whisper | Recognition failed: exit code 3, restarting...",
        "print yellow Model loaded successfully.",
        "log info MODEL_READY  | model=medium device=cpu compute=int8 beam=5 load=1.20s warmup=0.34s",
        "print green Model ready!",
    ];
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn press_during_engine_restart_waits() {
    let program = Program::ready(&json!({}));
    program.tell_engine_news(crash());
    // The recognition answers as soon as it is back.
    program.run(&json!([["hold", "dictation"], "voice_press", "voice_release", "screenshot_tap"]));
    program.tell_engine_news(restart());
    program.run(&json!(["run_deferred"]));
    let expected = [
        "log error MODEL_ERROR  | exit code 3; restarting",
        PRESSED,
        "screen send TakeScreenshot",
        "print green Model ready!",
        INSERTED,
    ];
    let beginnings = ["log error", PRESSED, "screen", "print green Model", "output insert"];
    assert_eq!(program.trace.take_only(&beginnings), expected);
}

#[test]
fn screenshots_work_without_the_recognition() {
    let program = Program::ready(&json!({"transcribe": {"error": "RuntimeError", "message": "exit code 3"}}));
    program.tell_engine_news(end_of_patience());
    let expected = [
        "log error MODEL_ERROR  | restart budget exceeded: exit code 3",
        "print red Recognition failed: exit code 3; giving up.",
        "balloon error Whisper | The speech recognition keeps failing. Restart Whisper; activity.log says why.",
        "tray Failed",
    ];
    assert_eq!(program.trace.take(), expected);

    program.run(&json!(["voice_press", "voice_release", "screenshot_tap"]));
    let expected = [
        "popup failed Voice Input Failed | Voice processing failed: exit code 3 | Action: voice-input",
        "screen send TakeScreenshot",
    ];
    assert_eq!(program.trace.take_only(&["popup", "screen"]), expected);
    assert_eq!(program.exit_code(), None);
}

#[test]
fn the_end_of_the_recognition_is_no_news_when_the_program_ends() {
    let program = Program::ready(&json!({}));
    program.run(&json!(["tray_stop"]));
    program.trace.take();
    program.tell_engine_news(crash());
    program.tell_engine_news(end_of_patience());
    assert_eq!(program.trace.take(), [""; 0]);
}

#[test]
fn a_download_reports_every_ten_percent() {
    let program = Program::ready(&json!({}));
    let total = 1_520_000_000;
    for part in 0..=1000 {
        let file = "model.bin".to_owned();
        program.tell_engine_news(EngineEvent::Downloading { file, done: total / 1000 * part, total });
    }
    let expected: Vec<_> = (0..=10)
        .map(|step| format!("print yellow Downloading model.bin: {}% of 1520 MB", step * 10))
        .collect();
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn a_small_download_does_not_look_empty() {
    let program = Program::ready(&json!({}));
    let (file, total) = ("silence.bin".to_owned(), 885_098);
    program.tell_engine_news(EngineEvent::Downloading { file, done: total, total });
    assert_eq!(program.trace.take(), ["print yellow Downloading silence.bin: 100% of 1 MB"]);
}

#[test]
fn a_model_that_fails_on_the_graphics_card_is_ready_once() {
    let error = json!({"error": "RuntimeError", "message": "CUDA out of memory"});
    let behaviour = json!({"cuda_devices": 1, "warm_up": [error, {}]});
    let program = Scene { behaviour, ..Scene::default() }.start();
    let expected = [
        "engine load cuda",
        "print yellow Loading model 'medium' on cuda (float16)...",
        "log error MODEL_ERROR  | CUDA unusable (CUDA out of memory); falling back to CPU int8.",
        "print red CUDA unusable (CUDA out of memory); using CPU.",
        "engine load cpu",
        "print yellow Loading model 'medium' on cpu (int8)...",
        "print yellow Model loaded successfully.",
        "log info MODEL_READY  | model=medium device=cpu compute=int8 beam=5 load=1.50s warmup=0.00s",
        "print green Model ready!",
        "banner cpu",
    ];
    let beginnings = [
        "engine",
        "print yellow Loading model",
        "print yellow Model",
        "print green Model",
        "print red",
        "log error",
        "log info MODEL",
        "banner cpu",
    ];
    assert_eq!(program.trace.take_only(&beginnings), expected);
}
