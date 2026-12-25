//! When the program cannot work, the user learns why, and can still stop or restart it.

use serde_json::{Value, json};
use whisper_tool::runtime::AfterFailedStart;

use crate::runtime::microphone::MENU;
use crate::runtime::world::{Program, Scene};

/// A program with a mistake in its configuration. The trace is empty.
fn failed_program(behaviour: Value) -> Program {
    let program = Scene { config: json!({"beam_size": 0}), behaviour, ..Scene::default() }.start();
    program.trace.take();
    program
}

#[test]
fn a_mistake_in_the_configuration_is_shown() {
    let program = Scene { config: json!({"beam_size": 0}), ..Scene::default() }.start();
    let expected = [
        "log error FATAL        | run() crashed before hotkey loop: \
         beam_size: expected a whole number above 0, got 0",
        "program_log FATAL during startup: beam_size: expected a whole number above 0, got 0",
        "print red Whisper: startup failed: beam_size: expected a whole number above 0, got 0",
        "popup failed Whisper: startup failed | beam_size: expected a whole number above 0, got 0 | 8 s",
        "balloon error Whisper: startup failed | beam_size: expected a whole number above 0, got 0",
        "tray Failed",
        "audio new system default",
        MENU,
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), None, "the red icon stays");
}

#[test]
fn two_actions_on_one_key_are_a_mistake() {
    let program = Scene { config: json!({"command_hotkey": "f21"}), ..Scene::default() }.start();
    let expected = [
        "keys bind f21 hold",
        "log error FATAL        | run() crashed before hotkey loop: \
         command_hotkey: Hotkey conflict: 'f21' is already bound to 'f21' (mode=hold)",
    ];
    assert_eq!(program.trace.take_only(&["keys", "audio warm", "engine", "log"]), expected);
}

#[test]
fn a_text_output_that_cannot_work_is_noticed_before_the_model_loads() {
    let error = json!({"error": "ValueError", "message": "paste_hotkey: there is no key 'ctrl_x'"});
    let program = Scene { behaviour: json!({"inserter_new": error}), ..Scene::default() }.start();
    let expected =
        ["log error FATAL        | run() crashed before hotkey loop: paste_hotkey: there is no key 'ctrl_x'"];
    assert_eq!(program.trace.take_only(&["audio warm", "engine", "log"]), expected);
}

#[test]
fn a_failed_start_ends_what_runs_already() {
    let error = json!({"error": "RuntimeError", "message": "socket in use"});
    let program = Scene { behaviour: json!({"hotkeys_start": error}), ..Scene::default() }.start();
    let lines = program.trace.take();
    let failure = lines.iter().position(|line| line == "keys start").unwrap() + 1;
    let expected = [
        "log error FATAL        | run() crashed before hotkey loop: socket in use",
        "program_log FATAL during startup: socket in use",
        "print red Whisper: startup failed: socket in use",
        "popup failed Whisper: startup failed | socket in use | 8 s",
        "balloon error Whisper: startup failed | socket in use",
        "tray Failed",
        "audio new system default",
        MENU,
        "output stop",
        "audio close",
        "screen stop Finish",
        "engine stop",
        "monitor stop",
    ];
    assert_eq!(lines[failure..], expected);
}

#[test]
fn a_failure_stays_the_reason_when_somebody_asks_to_stop_as_well() {
    let ctrl_c = json!(["raise", {"error": "KeyboardInterrupt"}]);
    let behaviour = json!({
        "hotkeys_start": {"error": "RuntimeError", "message": "socket in use"},
        "screen_stop": [{"during": [ctrl_c]}, {}],
    });
    let after_failed_start = AfterFailedStart::Exit;
    let program = Scene { behaviour, after_failed_start, ..Scene::default() }.start();
    let expected = [
        "screen stop Finish",
        "screen stop Abandon",
        "log info EXIT         | reason=exception: socket in use",
    ];
    assert_eq!(program.trace.take_only(&["screen stop", "log info EXIT"]), expected);
    assert_eq!(program.exit_code(), Some(1));
}

#[test]
fn a_bug_in_the_start_is_reported_like_an_error() {
    let program =
        Scene { behaviour: json!({"load_model": {"panic": "on purpose"}}), ..Scene::default() }.start();
    let expected = [
        "panic in start",
        "log error FATAL        | run() crashed before hotkey loop: internal error, see activity.log",
        "tray Failed",
    ];
    assert_eq!(program.trace.take_only(&["panic", "log error", "tray Failed"]), expected);
}

#[test]
fn the_program_works_without_the_check_of_the_web_addresses() {
    let error = json!({"error": "OSError", "message": "no more threads"});
    let program = Scene { behaviour: json!({"monitor_start": error}), ..Scene::default() }.start();
    program.run(&json!(["tray_stop"]));
    let expected = [
        "monitor start",
        "log error ENDPOINTS    | monitor cannot start: no more threads",
        "keys start",
        "keys stop",
    ];
    assert_eq!(program.trace.take_only(&["monitor", "log error", "keys st"]), expected);
}

#[test]
fn the_menu_offers_the_microphones_after_a_failed_start() {
    let mistake = Scene { config: json!({"beam_size": 0}), ..Scene::default() };
    let model = json!({"load_model": {"error": "RuntimeError", "message": "out of memory"}});
    let model = Scene { behaviour: model, ..Scene::default() };
    for scene in [mistake, model] {
        let program = Scene { chosen_microphone: Some("Realtek".to_owned()), ..scene }.start();
        let menu = MENU.replace("FromConfig", r#"Named("Realtek")"#);
        assert_eq!(program.trace.take_only(&["menu"]).last(), Some(&menu));
        program.run(&json!(["refresh_microphones"]));
        assert_eq!(program.trace.take(), [menu]);
        program.run(&json!([["choose_microphone", null], "tray_restart"]));
        let expected = ["file clear", MENU, "restart"];
        assert_eq!(program.trace.take_only(&["file", "menu", "audio", "restart"]), expected);
    }
}

#[test]
fn a_program_without_windows_ends_as_a_failure() {
    let program = Program::ready(&json!({}));
    program.run(&json!(["windows_fail"]));
    let expected = ["log info EXIT         | reason=exception: the windows do not work any more"];
    assert_eq!(program.trace.take_only(&["log info EXIT"]), expected);
    assert_eq!(program.exit_code(), Some(1));
}

#[test]
fn a_program_that_cannot_work_can_be_stopped() {
    let program = failed_program(json!({}));
    program.run(&json!(["tray_stop"]));
    let expected = [
        "program_log Tray: stop requested",
        "tray Stopping",
        "print yellow Shutting down...",
        "log info EXIT         | reason=clean",
        "print cyan Bye! (clean)",
        "program_log === Whisper stopped ===",
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_script_can_stop_a_program_that_cannot_work() {
    let program = failed_program(json!({}));
    program.run(&json!(["create_sentinel", "tick", "sentinel_state"]));
    assert_eq!(program.trace.take_only(&["stop file"]), ["stop file is gone"]);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn a_restart_that_fails_can_be_repeated() {
    let answers = json!([{"error": "OSError", "message": "not enough memory"}, {}]);
    let program = failed_program(json!({"restart": answers}));
    program.run(&json!(["tray_restart"]));
    let expected = [
        "program_log Tray: restart requested",
        "balloon info Whisper | Restarting...",
        "tray Stopping",
        "print yellow Shutting down...",
        "restart",
        "program_log Restart failed: not enough memory",
        "balloon error Whisper: restart failed | not enough memory",
        "tray Failed",
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), None);

    program.run(&json!(["tray_restart"]));
    assert_eq!(program.trace.take_only(&["restart"]), ["restart"]);
    assert_eq!(program.exit_code(), Some(0));
}

#[test]
fn keys_that_stop_working_are_reported() {
    let program = Program::ready(&json!({}));
    program.run(&json!([["raise", {"error": "RuntimeError"}]]));
    let expected = [
        "log error FATAL        | hotkey manager wait() crashed",
        "program_log FATAL: The hotkeys do not work any more. Restart Whisper.",
        "print red Whisper: hotkeys failed: The hotkeys do not work any more. Restart Whisper.",
        "popup failed Whisper: hotkeys failed | The hotkeys do not work any more. Restart Whisper. | 8 s",
        "balloon error Whisper: hotkeys failed | The hotkeys do not work any more. Restart Whisper.",
        "tray Failed",
        "audio new system default",
        MENU,
        "keys stop",
        "output stop",
        "audio close",
        "screen stop Finish",
        "engine stop",
        "monitor stop",
    ];
    assert_eq!(program.trace.take(), expected);
    assert_eq!(program.exit_code(), None);
}

#[test]
fn the_first_stop_after_a_failure_still_waits_for_a_video() {
    let steps = json!([["advance_clock", 5.0], "tray_stop", ["advance_clock", 5.0], "tray_stop"]);
    let program = Program::ready(&json!({"screen_stop": [{"during": steps}, {}]}));
    program.state().screen_activity.exporting = true;
    program.run(&json!([["raise", {"error": "RuntimeError"}]]));
    let expected = [
        "tray Failed",
        "screen stop Finish",
        "program_log Tray: stop requested",
        "tray Stopping",
        "program_log Tray: stop requested",
        "screen stop Abandon",
    ];
    assert_eq!(program.trace.take_only(&["screen", "tray", "program_log Tray"]), expected);
    assert_eq!(program.exit_code(), Some(0));
}
