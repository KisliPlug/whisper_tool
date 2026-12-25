//! What the user experiences while speaking, beyond the recorded cases.

use serde_json::json;
use tool_core::screen::ScreenActivity;

use crate::runtime::world::{Program, Scene};

/// The lines of a dictation where nothing goes wrong.
pub(crate) const PRESSED: &str = "log info KEY          | voice hotkey pressed";
pub(crate) const RELEASED: &str = "log info KEY          | voice hotkey released";
pub(crate) const IGNORED: &str = "log info KEY          | voice hotkey ignored: busy";
pub(crate) const INSERTED: &str = r#"output insert "Привет, мир!" into window 7"#;

#[test]
fn a_text_that_arrives_nowhere_is_shown() {
    let error = json!({"error": "OSError", "message": "clipboard is busy"});
    let program = Program::ready(&json!({"paste_now": error}));
    program.run(&json!(["voice_press", "voice_release"]));
    let expected = [
        INSERTED,
        r#"print red ✗ "Привет, мир!" — neither pasted nor copied: clipboard is busy"#,
        "log error VOICE_ERROR  | neither pasted nor copied: clipboard is busy text='Привет, мир!'",
        "cue VoiceError",
        "popup failed Voice Input Failed | The text was neither pasted nor copied: clipboard is busy \
         | Action: paste + clipboard | Heard: Привет, мир!",
    ];
    let beginnings = ["output insert", "print red ✗", "log error", "cue VoiceError", "popup"];
    assert_eq!(program.trace.take_only(&beginnings), expected);
}

#[test]
fn a_press_is_ignored_until_the_text_has_arrived() {
    let program = Program::ready(&json!({}));
    program.run(&json!([["hold", "dictation"], "voice_press", "voice_release"]));
    program.run(&json!(["voice_press", "voice_release", "run_deferred", "voice_press"]));
    let expected =
        [PRESSED, "audio start", RELEASED, IGNORED, RELEASED, "audio stop", INSERTED, PRESSED, "audio start"];
    assert_eq!(program.trace.take_only(&["log info KEY", "audio", "output insert"]), expected);
}

/// How somebody tries out the key of a headset that has just been connected.
#[test]
fn a_phrase_after_five_quick_presses_arrives_whole() {
    let (quick, phrase) =
        (json!({"samples": 4_000, "level": 0.05}), json!({"samples": 48_000, "level": 0.05}));
    let answers = [vec![quick; 5], vec![phrase]].concat();
    let program = Program::ready(&json!({
        "recorder_start": [{"takes": 1.5, "during": ["voice_release"]}, {}],
        "recorder_stop": answers,
    }));
    program.run(&json!(["voice_press"]));
    for _ in 1..5 {
        program.run(&json!([["advance_clock", 0.2], "voice_press", ["advance_clock", 0.1], "voice_release"]));
    }
    let skipped =
        "popup failed Voice Input Failed | Voice recording was too short (0.2s). | Action: voice-input";
    let quick_press = ["audio start", "audio stop", skipped];
    let beginnings = [
        "audio",
        "engine transcribe",
        "output insert",
        "popup failed",
        "log info KEY          | voice hotkey ignored",
    ];
    assert_eq!(program.trace.take_only(&beginnings), [quick_press; 5].concat());

    program.run(&json!(["voice_press", ["advance_clock", 3.0]]));
    assert_eq!(program.trace.take_only(&beginnings), ["audio start"], "no earlier release ends it");
    program.run(&json!(["voice_release"]));
    let expected = ["audio stop", "engine transcribe 48000 samples, configured", INSERTED];
    assert_eq!(program.trace.take_only(&beginnings), expected);
}

/// The service records on for 150 ms after the release, and they count: 0.4 s become 0.55 s. Its own test
/// `the_time_after_the_release_counts_as_a_part_of_the_recording` shows where these samples come from.
#[test]
fn a_press_a_little_shorter_than_the_shortest_recording_is_recognized() {
    let program = Program::ready(&json!({"recorder_stop": {"samples": 8_800, "level": 0.05}}));
    program.run(&json!(["voice_press", ["advance_clock", 0.4], "voice_release"]));
    let expected = ["engine transcribe 8800 samples, configured", INSERTED];
    assert_eq!(program.trace.take_only(&["engine transcribe", "output insert", "popup failed"]), expected);
}

#[test]
fn the_text_goes_to_the_window_of_the_key_press() {
    let program = Program::ready(&json!({}));
    let steps = json!(["voice_press", ["front_window", 8], "voice_release"]);
    program.run(&steps);
    program.run(&steps);
    let expected = [INSERTED, r#"output insert "Привет, мир!" into window 8"#];
    assert_eq!(program.trace.take_only(&["output insert"]), expected);
}

#[test]
fn a_command_can_be_spoken_in_another_language() {
    let config = json!({"language": "ru", "command_language": "auto"});
    let program = Scene { config, ..Scene::default() }.start();
    program.run(&json!(["voice_press", "voice_release", "command_press", "command_release"]));
    let expected = ["engine transcribe 24000 samples, configured", "engine transcribe 24000 samples, auto"];
    assert_eq!(program.trace.take_only(&["engine transcribe"]), expected);
}

#[test]
fn dictation_runs_while_export_runs() {
    let program = Program::ready(&json!({}));
    program.state().screen_activity =
        ScreenActivity { recording: true, exporting: true, open_editors: 2, ..ScreenActivity::default() };
    program.run(&json!(["voice_press", "voice_release"]));
    assert_eq!(program.trace.take_only(&["output insert", "clipboard"]), [INSERTED]);
}

#[test]
fn dictation_runs_while_picker_is_open() {
    let program = Program::ready(&json!({}));
    program.state().screen_activity.picking = true;
    program.run(&json!(["voice_press", "voice_release"]));
    let expected = [
        r#"clipboard set "Привет, мир!""#,
        r#"print green ✓ "Привет, мир!" (0.3s) — copied"#,
        "popup failed Voice Input Not Pasted | Text copied to clipboard; automatic paste failed. \
         | Action: paste + clipboard | Heard: Привет, мир!",
    ];
    let lines = program.trace.take_only(&["output insert", "clipboard", "print green", "popup"]);
    assert_eq!(lines, expected, "the paste keys would close the picker");
}

#[test]
fn a_text_that_cannot_be_copied_is_shown() {
    let program =
        Program::ready(&json!({"clipboard_copy": {"error": "OSError", "message": "access denied"}}));
    program.state().screen_activity.picking = true;
    program.run(&json!(["voice_press", "voice_release"]));
    let expected = [r#"print red ✗ "Привет, мир!" — neither pasted nor copied: access denied"#];
    assert_eq!(program.trace.take_only(&["print red ✗"]), expected);
}

#[test]
fn the_sign_names_the_microphone_that_records() {
    let steps = json!([["rename_microphone", "Realtek"]]);
    let program = Program::ready(&json!({"recorder_start": {"during": steps}}));
    program.run(&json!(["voice_press"]));
    let expected = ["indicator voice Mic (HP 320 FHD Webcam) · MME"];
    assert_eq!(program.trace.take_only(&["indicator"]), expected, "the last choice counts from now on");
}

#[test]
fn the_keys_for_the_screen_work_during_a_dictation() {
    let program = Program::ready(&json!({}));
    program.run(&json!(["voice_press", "video_tap", "screenshot_tap", "editor_tap", "voice_release"]));
    let expected =
        ["screen send ToggleVideo", "screen send TakeScreenshot", "screen send EditScreenshot", INSERTED];
    assert_eq!(program.trace.take_only(&["screen", "output insert"]), expected);
}

#[test]
fn worker_panic_returns_to_idle() {
    let program = Program::ready(&json!({"transcribe": [{"panic": "on purpose"}, {"text": "ok"}]}));
    program.run(&json!(["voice_press", "voice_release", "voice_press", "voice_release"]));
    let expected = [
        "log error VOICE_ERROR  | finalize crashed: internal error, see activity.log",
        "cue VoiceError",
        "popup failed Voice Input Failed | Voice processing failed: internal error, see activity.log \
         | Action: voice-input",
        r#"output insert "ok" into window 7"#,
    ];
    let lines = program.trace.take_only(&["log error", "cue VoiceError", "popup failed", "output insert"]);
    assert_eq!(lines, expected);
}

#[test]
fn a_bug_while_the_microphone_opens_is_reported() {
    let program = Program::ready(&json!({"recorder_start": [{"panic": "on purpose"}, {}]}));
    program.run(&json!(["voice_press", "voice_release", "voice_press"]));
    let expected =
        ["print red Microphone start failed: internal error, see activity.log", "print red ● Recording..."];
    assert_eq!(program.trace.take_only(&["print red"]), expected);
}

#[test]
fn the_next_press_works_when_no_thread_could_be_created() {
    let program = Program::ready(&json!({}));
    let thread = "audio-voice-start";
    program.run(&json!([["hold", thread], "voice_press"]));
    program.scheduler.lose(thread);
    program.settle();
    let expected = ["print red Microphone start failed: internal error, see activity.log"];
    assert_eq!(program.trace.take_only(&["print red", "audio"]), expected);

    program.run(&json!(["voice_release", "voice_press"]));
    program.scheduler.release(thread);
    program.settle();
    assert_eq!(program.trace.take_only(&["print red"]), ["print red ● Recording..."]);
}

#[test]
fn nobody_hears_about_a_dictation_that_the_end_cuts_off() {
    let cut_off = [
        json!({"recorder_stop": {"error": "OSError", "message": "closed", "during": ["tray_stop"]}}),
        json!({"transcribe": {"error": "RuntimeError", "message": "stopped", "during": ["tray_stop"]}}),
        json!({"paste_now": {"error": "OSError", "message": "stopped", "during": ["tray_stop"]}}),
    ];
    for behaviour in cut_off {
        let program = Program::ready(&behaviour);
        program.run(&json!(["voice_press", "voice_release"]));
        let lines = program.trace.take_only(&["popup", "print green", "log error", "cue VoiceError"]);
        assert_eq!(lines, [""; 0], "{behaviour}");
        assert_eq!(program.exit_code(), Some(0), "{behaviour}");
    }
}
