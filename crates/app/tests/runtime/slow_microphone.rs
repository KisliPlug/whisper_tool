//! Drivers that answer late or never. The user must be able to go on with the work.

use serde_json::json;

use crate::runtime::dictation::{IGNORED, INSERTED, PRESSED, RELEASED};
use crate::runtime::world::Program;

#[test]
fn a_release_while_the_microphone_hangs_is_one_problem() {
    let program =
        Program::ready(&json!({"recorder_start": [{"during": ["voice_release"], "hang": true}, {}]}));
    program.run(&json!(["voice_press"]));
    let expected = [
        PRESSED,
        "output capture target",
        "audio start",
        RELEASED,
        "indicator off",
        "cue VoiceStop",
        "indicator off",
        "log warning AUDIO_WARN   | voice start timed out after 3.0s; recorder replaced",
        "print red Microphone start timed out; recorder reset.",
        "cue VoiceError",
        "popup failed Voice Input Failed | The selected microphone did not start in time. \
         Recorder was reset; check input_device if this repeats. | Input: system default",
    ];
    assert_eq!(program.trace.take(), expected);

    program.run(&json!(["voice_press", "voice_release"]));
    assert_eq!(program.trace.take_only(&["output insert"]), [INSERTED], "the next press works");
}

#[test]
fn a_short_press_ends_the_recording_once() {
    let program = Program::ready(&json!({
        "recorder_start": {"takes": 0.4, "during": ["voice_release"]},
        "recorder_stop": {},
    }));
    program.run(&json!(["voice_press"]));
    let expected = [
        PRESSED,
        "output capture target",
        "audio start",
        RELEASED,
        "indicator off",
        "cue VoiceStop",
        "audio stop",
        "print yellow No audio captured.",
        "log info VOICE_EMPTY  | no audio captured",
        "popup failed Voice Input Failed | No audio was captured for voice input. | Action: voice-input",
    ];
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn a_short_press_of_the_command_key_ends_the_recording_once() {
    let program = Program::ready(&json!({
        "recorder_start": {"during": ["command_release"]},
        "recorder_stop": {},
    }));
    program.run(&json!(["command_press"]));
    let expected = [
        "audio start",
        "audio stop",
        "popup failed Command Failed | No audio was captured for the command hotkey. \
         | Command: voice-command",
    ];
    assert_eq!(program.trace.take_only(&["audio", "popup"]), expected);
}

#[test]
fn a_second_press_while_the_microphone_opens_loses_nothing() {
    let program =
        Program::ready(&json!({"recorder_start": [{"during": ["voice_release", "voice_press"]}, {}]}));
    program.run(&json!(["voice_press", "voice_release"]));
    let expected = [PRESSED, "audio start", RELEASED, IGNORED, "audio stop", INSERTED, RELEASED];
    assert_eq!(program.trace.take_only(&["log info KEY", "audio", "output insert"]), expected);
}

#[test]
fn the_program_answers_while_a_new_microphone_hangs() {
    let steps = json!(["voice_press", "screenshot_tap", ["note", "the driver gives up"]]);
    let program = Program::ready(&json!({"recorder_warmup": {"during": steps, "hang": true}}));
    program.run(&json!([["choose_microphone", "HP 320"]]));
    let expected = [
        "audio use HP 320",
        "audio warm up",
        PRESSED,
        "audio start",
        "screen send TakeScreenshot",
        "the driver gives up",
        "popup failed Microphone Warmup Timed Out | Startup continued, but the selected microphone \
         may be slow or unavailable. | Input: Mic (HP 320 FHD Webcam) · MME",
    ];
    let beginnings = ["audio", "log info KEY", "screen", "the driver", "popup failed"];
    assert_eq!(program.trace.take_only(&beginnings), expected);
}

#[test]
fn the_last_choice_is_opened_as_soon_as_the_driver_is_ready() {
    let steps = json!([["choose_microphone", "Realtek"], ["advance_clock", 2.0]]);
    let program = Program::ready(&json!({"recorder_warmup": [{"during": steps}, {}]}));
    program.run(&json!([["choose_microphone", "HP 320"]]));
    let expected = ["audio use HP 320", "audio warm up", "audio use Realtek", "audio warm up"];
    assert_eq!(program.trace.take_only(&["audio"]), expected);
}

#[test]
fn the_end_does_not_wait_for_a_microphone_that_hangs() {
    let steps = json!(["tray_stop", ["note", "the driver gives up"]]);
    let program = Program::ready(&json!({"recorder_start": {"during": steps, "hang": true}}));
    program.run(&json!(["voice_press"]));
    let expected =
        ["audio start", "audio close", "log info EXIT         | reason=clean", "the driver gives up"];
    assert_eq!(program.trace.take_only(&["audio", "log info EXIT", "the driver", "popup"]), expected);
    assert_eq!(program.exit_code(), Some(0));
}
