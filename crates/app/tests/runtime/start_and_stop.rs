//! The order in which everything begins and ends.

use std::time::Duration;

use serde_json::{Value, json};

use crate::runtime::microphone::MENU;
use crate::runtime::world::{Program, Scene};

/// The steps of the end, and the call that each of them makes.
const STEPS: [(&str, &str); 7] = [
    ("focus_lock.restore_if_locked", "focus restore"),
    ("hotkey_mgr.stop", "keys stop"),
    ("inserter.shutdown", "output stop"),
    ("audio_recorder.close", "audio close"),
    ("screen.stop", "screen stop Finish"),
    ("engine.stop", "engine stop"),
    ("endpoint_monitor.stop", "monitor stop"),
];

/// A program that waits for a key and has changed the setting of the focus lock.
fn listening_program(mut behaviour: Value) -> Program {
    if behaviour["focus_restore"].is_null() {
        behaviour["focus_restore"] = json!({"level": "INFO", "line": "FOCUS_LOCK   | auto-restored on exit"});
    }
    Program::ready(&behaviour)
}

/// The same while a video is being saved. `steps` happen before it is complete, unless it is given up.
fn saving_program(steps: &Value) -> Program {
    let program = listening_program(json!({"screen_stop": [{"during": steps}, {}]}));
    program.state().screen_activity.exporting = true;
    program
}

#[test]
fn hotkeys_start_last() {
    let program = Scene::default().start();
    let expected = [
        "keys bind f21 hold",
        "keys bind f19 hold",
        "keys bind ctrl+f17 toggle",
        "keys bind f20 toggle",
        "keys bind f17 toggle",
        "keys bind f18 toggle",
        "audio new system default",
        "tray Running { process_id: 4321 }",
        "program_log Whisper started (pid 4321)",
        "balloon info Whisper started | The speech model is loading. The keys work when it is ready.",
        MENU,
        "log info BOOT         | version=1.2.3 platform=Windows 11 backend=windows device=auto model=medium \
         argv=['whisper-tool.exe', '--config', 'C:\\\\whisper\\\\config.yaml']",
        "print yellow Loading Whisper model 'medium'... (first run downloads ~1-3 GB)",
        "engine load cpu",
        "print yellow Loading model 'medium' on cpu (int8)...",
        "print yellow Model loaded successfully.",
        "log info MODEL_READY  | model=medium device=cpu compute=int8 beam=5 load=1.50s warmup=0.25s",
        "print green Model ready!",
        "audio warm up",
        "log info AUDIO_INPUT  | Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 \
         output_sr=16000",
        "print cyan Microphone ready: Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 \
         output_sr=16000",
        "screen start",
        "monitor start",
        "banner cpu",
        "banner microphone Mic (HP 320 FHD Webcam) · MME",
        "log info READY        | voice=f21 cmd=f19 focus=ctrl+f17 video=f20 shot=f17 shot_edit=f18",
        "keys start",
        "print green Listening...",
    ];
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn a_restarted_program_says_so() {
    let program = Scene { is_restarted: true, ..Scene::default() }.start();
    assert_eq!(program.trace.take_only(&["balloon"]), ["balloon info Whisper | Restarted."]);
}

#[test]
fn focus_lock_is_restored_first() {
    let program = listening_program(json!({}));
    program.run(&json!(["tray_stop"]));
    let expected = [
        "program_log Tray: stop requested",
        "tray Stopping",
        "print yellow Shutting down...",
        "focus restore",
        "log info FOCUS_LOCK   | auto-restored on exit",
        "keys stop",
        "output stop",
        "audio close",
        "screen stop Finish",
        "engine stop",
        "monitor stop",
        "log info EXIT         | reason=clean",
        "print cyan Bye! (clean)",
        "program_log === Whisper stopped ===",
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn hung_step_does_not_block_stop() {
    for (hung, _) in STEPS {
        let program = listening_program(json!({}));
        program.scheduler.hold(hung);
        program.run(&json!(["tray_stop"]));
        let time = program.time_until_exit();
        assert!(time <= Duration::from_secs(3), "{hung}: {time:?}");
        let others: Vec<_> = STEPS.iter().filter(|(step, _)| *step != hung).map(|(_, call)| *call).collect();
        assert_eq!(program.trace.take_only(&STEPS.map(|(_, call)| call)), others, "{hung}");
        assert_eq!(program.exit_code(), Some(0), "{hung}");
    }
}

#[test]
fn steps_that_hang_together_do_not_take_longer() {
    let program = listening_program(json!({}));
    for (step, _) in STEPS {
        program.scheduler.hold(step);
    }
    program.run(&json!(["tray_stop"]));
    assert_eq!(program.time_until_exit(), Duration::from_secs(3));
    let expected = [
        "log error EXIT_ERROR   | focus_lock.restore_if_locked failed: no answer for 0.5s",
        "log error EXIT_ERROR   | hotkey_mgr.stop failed: no answer for 1.5s",
        "log error EXIT_ERROR   | inserter.shutdown failed: no answer for 1.5s",
        "log error EXIT_ERROR   | audio_recorder.close failed: no answer for 1.5s",
        "log error EXIT_ERROR   | engine.stop failed: no answer for 1.5s",
        "log error EXIT_ERROR   | endpoint_monitor.stop failed: no answer for 1.5s",
        "log error EXIT_ERROR   | focus_lock.restore_if_locked failed: no answer for 3.0s",
        "log error EXIT_ERROR   | screen.stop failed: no answer for 2.5s",
        "log info EXIT         | reason=clean",
    ];
    assert_eq!(program.trace.take_only(&["log"]), expected);
}

#[test]
fn a_slow_focus_lock_is_still_restored() {
    let program = listening_program(json!({}));
    let slow = "focus_lock.restore_if_locked";
    program.scheduler.hold(slow);
    program.run(&json!(["tray_stop", ["advance_clock", 1.0]]));
    assert_eq!(program.exit_code(), None, "the setting of the user is worth a moment");
    program.scheduler.release(slow);
    program.settle();
    assert_eq!(program.trace.take_only(&["keys stop", "focus restore"]), ["keys stop", "focus restore"]);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_late_key_press_does_not_change_the_setting_again() {
    let program = listening_program(json!({}));
    program.run(&json!([["hold", "focus-lock"], "focus_tap", "tray_stop"]));
    program.scheduler.release("focus-lock");
    program.settle();
    assert_eq!(program.trace.take_only(&["focus"]), ["focus restore"]);
}

#[test]
fn a_step_that_panics_does_not_skip_the_others() {
    let bug = json!({"panic": "on purpose"});
    let program = listening_program(json!({
        "focus_restore": bug,
        "hotkeys_stop": bug,
        "inserter_shutdown": bug,
        "recorder_close": bug,
        "screen_stop": bug,
        "engine_stop": bug,
        "monitor_stop": bug,
    }));
    program.run(&json!(["tray_stop"]));
    let mut expected: Vec<_> = STEPS
        .iter()
        .map(|(step, _)| format!("log error EXIT_ERROR   | {step} failed: internal error, see activity.log"))
        .collect();
    expected.push("log info EXIT         | reason=clean".to_owned());
    assert_eq!(program.trace.take_only(&["log"]), expected);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_script_ends_the_program_with_a_file() {
    let program = listening_program(json!({}));
    program.run(&json!(["voice_press"]));
    program.trace.take();
    program.run(&json!(["create_sentinel", ["advance_clock", 0.25], "sentinel_state"]));
    let expected = [
        "log info SHUTDOWN     | sentinel requested stop",
        "tray Stopping",
        "print yellow Shutting down...",
        "indicator off",
        "focus restore",
        "log info FOCUS_LOCK   | auto-restored on exit",
        "keys stop",
        "output stop",
        "audio close",
        "screen stop Finish",
        "engine stop",
        "monitor stop",
        "log info EXIT         | reason=clean",
        "print cyan Bye! (clean)",
        "program_log === Whisper stopped ===",
        "stop file is gone",
    ];
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn only_what_exists_already_is_ended() {
    let behaviour = json!({"load_model": {"during": ["tray_stop"]}});
    let program = Scene { behaviour, ..Scene::default() }.start();
    let lines =
        program.trace.take_only(&["engine", "output", "audio", "screen", "monitor", "keys st", "log error"]);
    assert_eq!(lines, ["audio new system default", "engine load cpu", "output stop", "audio close"]);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_service_that_comes_too_late_is_ended() {
    let behaviour = json!({"screen_start": {"during": [["hold", "engine.stop"], "tray_stop"]}});
    let program = Scene { behaviour, ..Scene::default() }.start();
    let expected = ["screen start", "monitor start", "screen stop Finish", "monitor stop"];
    assert_eq!(program.trace.take_only(&["screen", "monitor", "keys st"]), expected);
    program.time_until_exit();
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn restart_starts_new_process_after_export() {
    let program = saving_program(&json!([["advance_clock", 30.0], ["note", "video saved"]]));
    program.run(&json!(["tray_restart"]));
    let time = program.time_until_exit();
    assert_eq!(time, Duration::from_millis(4200), "the user wants to read what has become of the video");
    let expected = [
        "program_log Tray: restart requested",
        "balloon info Whisper | Restarting...",
        "tray Stopping",
        "print yellow Shutting down...",
        "focus restore",
        "log info FOCUS_LOCK   | auto-restored on exit",
        "keys stop",
        "output stop",
        "audio close",
        "screen stop Finish",
        "engine stop",
        "monitor stop",
        "video saved",
        "restart",
        "log info EXIT         | reason=clean",
        "print cyan Bye! (clean)",
        "program_log === Whisper stopped ===",
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_video_that_has_just_been_saved_is_no_failure() {
    // The time for the step is over between the end of the video and the end of the step.
    let steps = json!([["advance_clock", 2.0], "video_saved", ["advance_clock", 1.0]]);
    let program = saving_program(&steps);
    program.run(&json!(["tray_stop"]));
    assert_eq!(program.time_until_exit(), Duration::from_millis(4200), "the popup can be read");
    assert_eq!(program.trace.take_only(&["log error"]), [""; 0]);
}

#[test]
fn a_second_stop_gives_a_video_up() {
    let program = saving_program(&json!([["advance_clock", 30.0], "tray_stop"]));
    program.run(&json!(["tray_stop"]));
    let expected = ["screen stop Finish", "screen stop Abandon", "log info EXIT         | reason=clean"];
    assert_eq!(program.trace.take_only(&["screen", "log info EXIT"]), expected);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_restart_does_not_give_a_video_up() {
    let program = saving_program(&json!([["advance_clock", 1.0], "tray_restart", ["note", "video saved"]]));
    program.run(&json!(["tray_stop"]));
    program.time_until_exit();
    let expected = ["screen stop Finish", "video saved", "restart"];
    assert_eq!(program.trace.take_only(&["screen", "video", "restart"]), expected);
}

#[test]
fn a_stop_file_that_cannot_be_deleted_is_one_request() {
    let program = saving_program(&json!([["advance_clock", 10.0], ["note", "video saved"]]));
    program.run(&json!(["sentinel_unlink_fails_once", "tick"]));
    program.time_until_exit();
    let lines = program.trace.take_only(&["screen", "video", "log info SHUTDOWN", "log error SHUTDOWN"]);
    let [request, error, stop, saved] = &lines[..] else { panic!("{lines:#?}") };
    assert_eq!(request, "log info SHUTDOWN     | sentinel requested stop");
    assert!(error.starts_with("log error SHUTDOWN     | sentinel check failed: "), "{error}");
    assert_eq!([stop, saved], ["screen stop Finish", "video saved"]);
}

#[test]
fn a_new_stop_file_is_a_new_request() {
    let program = saving_program(&json!([["advance_clock", 1.0], "create_sentinel", "tick"]));
    program.run(&json!(["create_sentinel", "tick"]));
    let expected = ["screen stop Finish", "screen stop Abandon"];
    assert_eq!(program.trace.take_only(&["screen"]), expected);
    assert_eq!(program.exit_code(), Some(0));
}
