//! The user chooses a microphone, in the menu or in the file that remembers it.

use serde_json::json;

use crate::runtime::dictation::INSERTED;
use crate::runtime::world::{Program, Scene};

const SWITCHED: &str = "popup Microphone Switched | Voice input now records from this device. \
                        | Input: Mic (HP 320 FHD Webcam) · MME";

/// The menu as long as nobody has chosen a microphone.
pub(crate) const MENU: &str = "menu Microsoft Sound Mapper - Input, *Mic (Realtek USB Audio), \
                               Mic (HP 320 FHD Webcam), Mic (HP 320 FHD Webcam) \
                               | active FromConfig | configured nothing";

#[test]
fn override_from_menu_is_applied_once() {
    let program = Program::ready(&json!({}));
    program.run(&json!([["choose_microphone", "HP 320"]]));
    let expected = [
        "file write HP 320",
        "program_log Tray: microphone override set to 'HP 320'",
        "balloon info Microphone | Voice input switches to: HP 320",
        "menu Microsoft Sound Mapper - Input, *Mic (Realtek USB Audio), Mic (HP 320 FHD Webcam), \
         Mic (HP 320 FHD Webcam) | active Named(\"HP 320\") | configured nothing",
        "audio use HP 320",
        "log info AUDIO_INPUT  | switched to Mic (HP 320 FHD Webcam) · MME",
        "print cyan Microphone switched: Mic (HP 320 FHD Webcam) · MME",
        SWITCHED,
        "audio warm up",
        "log info AUDIO_INPUT  | Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 \
         output_sr=16000",
        "print cyan Microphone ready: Mic (HP 320 FHD Webcam) · MME | in=2 default_sr=44100 capture_sr=44100 \
         output_sr=16000",
    ];
    assert_eq!(program.trace.take(), expected);

    program.run(&json!([["advance_clock", 3.0], ["choose_microphone", "HP 320"]]));
    let lines = program.trace.take_only(&["audio", "popup"]);
    assert_eq!(lines, [""; 0], "neither the file nor the same choice is news");
}

#[test]
fn the_last_choice_during_a_dictation_counts() {
    let program = Program::ready(&json!({}));
    program.run(&json!([
        "voice_press",
        ["choose_microphone", "Realtek"],
        ["choose_microphone", "HP 320"],
        ["advance_clock", 2.0],
        "voice_release",
    ]));
    let expected = ["audio start", "audio stop", INSERTED, "audio use HP 320", SWITCHED, "audio warm up"];
    assert_eq!(program.trace.take_only(&["audio", "output insert", "popup Microphone"]), expected);
}

#[test]
fn a_change_is_complete_before_the_next_key_press() {
    let program = Program::ready(&json!({}));
    program.run(&json!([["hold", "microphone"], ["choose_microphone", "HP 320"], "voice_press"]));
    program.scheduler.release("microphone");
    program.settle();
    program.run(&json!(["voice_release"]));
    let expected = ["audio use HP 320", SWITCHED, "audio start", "audio warm up", "audio stop"];
    assert_eq!(program.trace.take_only(&["audio", "popup Microphone"]), expected);
}

#[test]
fn the_configuration_decides_again() {
    let config = json!({"input_device": "Realtek"});
    let chosen_microphone = Some("HP 320".to_owned());
    let program = Scene { config, chosen_microphone, ..Scene::default() }.start();
    assert_eq!(program.trace.take_only(&["audio new"]), ["audio new HP 320"]);
    program.run(&json!([["choose_microphone", null]]));
    let expected = [
        "file clear",
        "program_log Tray: microphone override cleared",
        "balloon info Microphone | Voice input follows config.yaml again.",
        "menu Microsoft Sound Mapper - Input, *Mic (Realtek USB Audio), Mic (HP 320 FHD Webcam), \
         Mic (HP 320 FHD Webcam) | active FromConfig | configured Realtek",
        "audio use Realtek",
        "audio warm up",
    ];
    assert_eq!(program.trace.take_only(&["file", "program_log", "balloon", "menu", "audio"]), expected);
}

#[test]
fn the_system_default_beats_the_configuration() {
    let program = Scene { config: json!({"input_device": "Realtek"}), ..Scene::default() }.start();
    program.trace.take();
    program.run(&json!([["choose_microphone", "system default"]]));
    let expected = [
        "file write default",
        "menu Microsoft Sound Mapper - Input, *Mic (Realtek USB Audio), Mic (HP 320 FHD Webcam), \
         Mic (HP 320 FHD Webcam) | active SystemDefault | configured Realtek",
        "audio use system default",
        "audio warm up",
    ];
    assert_eq!(program.trace.take_only(&["file", "menu", "audio"]), expected);
}

#[test]
fn a_choice_that_cannot_be_remembered_changes_nothing() {
    let error = json!({"error": "OSError", "message": "access denied"});
    let program = Program::ready(&json!({"override_write": error, "override_delete": error}));
    program.run(&json!([["choose_microphone", "HP 320"], ["choose_microphone", null]]));
    let expected = [
        "file write HP 320",
        "program_log Could not write microphone override: access denied",
        "balloon error Microphone | Could not switch microphone: access denied",
        "file clear",
        "program_log Could not clear microphone override: access denied",
        "balloon error Microphone | Could not switch microphone: access denied",
    ];
    assert_eq!(program.trace.take(), expected);
}

#[test]
fn a_file_that_cannot_be_read_changes_nothing() {
    let answers = json!([{"error": "OSError", "message": "file in use"}, {}]);
    let program = Program::ready(&json!({"override_read": answers}));
    program.run(&json!([["write_override", "HP 320"], ["advance_clock", 1.0]]));
    let expected = [
        "log warning AUDIO_WARN   | override read failed: file in use",
        "program_log Could not read microphone override: file in use",
    ];
    assert_eq!(program.trace.take(), expected);

    program.run(&json!([["advance_clock", 1.0]]));
    assert_eq!(program.trace.take_only(&["audio use"]), ["audio use HP 320"], "now it can be read");
}

#[test]
fn a_file_that_cannot_be_read_at_first_still_counts() {
    let program = Scene {
        config: json!({"input_device": "Realtek"}),
        behaviour: json!({"override_read": [{"error": "OSError", "message": "file in use"}, {}]}),
        chosen_microphone: Some("HP 320".to_owned()),
        ..Scene::default()
    }
    .start();
    let expected = [
        "log warning AUDIO_WARN   | override read failed: file in use",
        "audio new Realtek",
        "audio use HP 320",
        "audio warm up",
    ];
    assert_eq!(program.trace.take_only(&["log warning", "audio"]), expected);
}

#[test]
fn a_change_that_failed_can_be_repeated() {
    let answers = json!([{"error": "RuntimeError", "message": "device busy"}, {}]);
    let program = Program::ready(&json!({"recorder_set_device": answers}));
    let choice = json!([["choose_microphone", "HP 320"]]);
    program.run(&choice);
    let expected = ["audio use HP 320", "log error AUDIO_ERROR  | microphone switch failed: device busy"];
    assert_eq!(program.trace.take_only(&["audio", "log", "popup"]), expected);

    program.run(&choice);
    assert_eq!(program.trace.take_only(&["audio use", "popup"]), ["audio use HP 320", SWITCHED]);
}

#[test]
fn a_warm_up_for_which_no_thread_could_be_created_is_made_up_for() {
    let program = Program::ready(&json!({}));
    program.run(&json!([["hold", "microphone"], ["choose_microphone", "HP 320"]]));
    program.scheduler.lose("microphone");
    program.run(&json!(["refresh_microphones"]));
    assert_eq!(program.trace.take_only(&["audio"]), ["audio use HP 320"]);

    program.scheduler.release("microphone");
    program.settle();
    assert_eq!(program.trace.take_only(&["audio"]), ["audio warm up"]);
}

#[test]
fn a_choice_while_the_model_loads_counts_from_the_beginning() {
    let behaviour = json!({"load_model": {"during": [["choose_microphone", "HP 320"]]}});
    let program = Scene { behaviour, ..Scene::default() }.start();
    let expected = [
        "audio new system default",
        "engine load cpu",
        "audio use HP 320",
        "audio warm up",
        "banner microphone Mic (HP 320 FHD Webcam) · MME",
        "keys start",
    ];
    assert_eq!(program.trace.take_only(&["audio", "engine", "banner microphone", "keys start"]), expected);
}

#[test]
fn a_list_is_not_newer_because_it_is_shown_again() {
    let program = Program::ready(&json!({}));
    let first = program.trace.listed_at();
    assert!(first.is_some());
    program.run(&json!([["choose_microphone", "HP 320"]]));
    assert_eq!(program.trace.listed_at(), first);

    program.behaviour().change(&json!({"devices": {"error": "RuntimeError", "message": "driver crashed"}}));
    program.run(&json!(["refresh_microphones"]));
    assert_eq!(program.trace.listed_at(), first, "nothing has been read");

    program.behaviour().change(&json!({"devices": {}}));
    program.run(&json!(["refresh_microphones"]));
    assert!(program.trace.listed_at() > first);
}

#[test]
fn a_list_of_devices_that_fails_can_be_read_again() {
    let answers = json!([{"error": "RuntimeError", "message": "driver crashed"}, {}]);
    let program = Scene { behaviour: json!({"devices": answers}), ..Scene::default() }.start();
    let expected = [
        "program_log Microphone list failed: driver crashed",
        "menu  | active FromConfig | configured nothing",
    ];
    assert_eq!(program.trace.take_only(&["program_log Microphone", "menu"]), expected);

    program.run(&json!(["refresh_microphones"]));
    assert_eq!(program.trace.take(), [MENU]);
}
