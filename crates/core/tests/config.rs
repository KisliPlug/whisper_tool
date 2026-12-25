//! Recorded configuration files still lead to the same settings.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tool_core::config::{InsertMode, ScreenSettings, Settings, load};
use tool_core::device_reference::DeviceReference;
use tool_core::paths::expand_user;
use tool_core::speech::LanguageRequest;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// These files used to be accepted, and the program failed later or did something else than the user meant.
const REFUSED: &[(&[usize], &str)] = &[
    (&[36], "screen.enabled: expected true or false, got null"),
    (&[40, 41], "hotkey: expected text in quotes, got null"),
    (&[118], "hotkey: expected text in quotes, got 21"),
    (&[60, 61, 62, 63, 64, 65, 66, 67], "focus_lock_auto_enable: expected true or false, got "),
    (&[68], "language: expected a language code in quotes or auto, got no"),
    // Zero, negative, broken, endless and undefined numbers, and text.
    (
        &[
            71, 73, 75, 80, 81, 82, 83, 84, 85, 87, 88, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101,
            102, 103, 104, 105, 107, 108, 111, 113, 114, 115, 116,
        ],
        "beam_size: expected a whole number above 0, got ",
    ),
    (&[117], "input_keepalive_ms: expected a number of milliseconds, got \"1000\""),
    (&[132], "input_device: expected a device name in quotes, a device number or null, got true"),
    (&[133], "input_device: expected a device name in quotes, a device number or null, got a list"),
    (&[145], "allowed_languages: expected a list of language codes in quotes, got a group of keys"),
];

/// Other files that are read differently, and why.
const CHANGED: &[(usize, &str)] = &[
    (119, "a date is text like any other word"),
    (120, "a date is text like any other word"),
    (153, "`%YAML 2.0` in the first line is ignored, because there is no such version"),
    (171, "a tab after the colon is as good as a space"),
];

fn refusal(index: usize) -> Option<&'static str> {
    REFUSED.iter().find(|(cases, _)| cases.contains(&index)).map(|(_, error)| *error)
}

#[test]
fn recorded_files_give_the_same_settings() {
    tool_fixtures::replay(CRATE, "config_load", CHANGED, |case| {
        let index = case.index;
        let file = case.input["file"].as_str().expect("every case has a file");
        let settings = load(&Path::new(CRATE).join("tests/fixtures").join(file));
        match (settings, refusal(index)) {
            (Err(error), Some(expected)) => {
                assert!(error.to_string().starts_with(expected), "case {index}, {file}: {error}");
            }
            (Ok(_), Some(_)) => panic!("case {index}, {file}: a wrong value has been accepted"),
            (Ok(settings), None) => {
                assert_eq!(settings, settings_from(&case.output["config"]), "case {index}, {file}");
            }
            (Err(error), None) => assert_eq!(case.output["ok"], false, "case {index}, {file}: {error}"),
        }
    });
}

#[test]
fn files_that_are_read_differently_are_accepted() {
    let read = |name: &str| load(&Path::new(CRATE).join("tests/fixtures/yaml").join(name)).unwrap();
    assert_eq!(read("date-model.yaml").model_size, "2024-01-02");
    assert_eq!(read("datetime-model.yaml").model_size, "2024-01-02 03:04:05");
    assert_eq!(read("yaml-directive-2.yaml").hotkey, "f1");
    assert_eq!(read("err-tab-after-colon.yaml").hotkey, "f13");
}

#[test]
fn the_file_that_comes_with_the_program_is_accepted() {
    let file = Path::new(CRATE).join("../../config.yaml");
    assert!(file.is_file());
    load(&file).unwrap();
}

/// The settings that the recorded values stand for.
fn settings_from(recorded: &Value) -> Settings {
    let text = |key: &str| text(&recorded[key]);
    let number = |key: &str| number(&recorded[key]);
    let switch = |key: &str| recorded[key].as_bool().expect("a switch");
    Settings {
        hotkey: text("hotkey"),
        command_hotkey: text("command_hotkey"),
        focus_lock_hotkey: text("focus_lock_hotkey"),
        command_language: language(&recorded["command_language"])
            .map_or(LanguageRequest::Configured, LanguageRequest::Forced),
        language: language(&recorded["language"]),
        allowed_languages: languages(&recorded["allowed_languages"]),
        focus_lock_auto_enable: switch("focus_lock_auto_enable"),
        sound_feedback: switch("sound_feedback"),
        input_device: device(&recorded["input_device"]),
        // `auto` and `null` are not numbers.
        input_sample_rate: recorded["input_sample_rate"].as_f64().map(|rate| rate as u32),
        input_keepalive: Duration::from_millis(number("input_keepalive_ms") as u64),
        model_size: text("model_size"),
        device: text("device"),
        compute_type: text("compute_type"),
        beam_size: number("beam_size") as u32,
        sample_rate: number("sample_rate") as u32,
        min_duration: number("min_duration"),
        insert_mode: if text("insert_mode") == "typing" { InsertMode::Typing } else { InsertMode::Clipboard },
        paste_hotkey: text("paste_hotkey"),
        endpoint_monitor_path: path(&recorded["endpoint_monitor_path"]),
        screen: screen_from(&recorded["screen"]),
    }
}

fn screen_from(recorded: &Value) -> ScreenSettings {
    ScreenSettings {
        enabled: recorded["enabled"].as_bool().expect("a switch"),
        video_hotkey: text(&recorded["video_hotkey"]),
        screenshot_hotkey: text(&recorded["screenshot_hotkey"]),
        screenshot_edit_hotkey: text(&recorded["screenshot_edit_hotkey"]),
        video_fps: number(&recorded["video_fps"]),
        output_dir: path(&recorded["output_dir"]),
    }
}

fn text(value: &Value) -> String {
    value.as_str().expect("a text").to_owned()
}

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn path(value: &Value) -> PathBuf {
    expand_user(&text(value))
}

fn language(value: &Value) -> Option<String> {
    value.as_str().filter(|code| *code != "auto").map(str::to_owned)
}

fn languages(value: &Value) -> Vec<String> {
    match value {
        Value::Array(codes) => codes.iter().map(text).collect(),
        single => language(single).into_iter().collect(),
    }
}

fn device(value: &Value) -> DeviceReference {
    match value {
        Value::Null => DeviceReference::SystemDefault,
        Value::Number(index) => DeviceReference::Index(index.as_i64().expect("a whole number")),
        name => DeviceReference::parse(&text(name)),
    }
}
