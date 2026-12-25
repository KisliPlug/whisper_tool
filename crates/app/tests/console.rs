//! The recorded banners and device tables.

use std::path::PathBuf;

use serde_json::Value;
use tool_core::audio_input::InputDevice;
use tool_core::config::{ScreenSettings, Settings};
use tool_core::device_reference::DeviceReference;
use tool_core::speech::Device;
use whisper_tool::console::{BannerFacts, banner, device_table};

const CRATE_FOLDER: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn recorded_banners_look_the_same() {
    for case in tool_fixtures::load(CRATE_FOLDER, "banner") {
        let settings = settings(&case.input);
        let facts = BannerFacts {
            settings: &settings,
            device: if case.input["device"] == "cuda" { Device::Cuda } else { Device::Cpu },
            microphone: case.input["microphone"].as_str().unwrap(),
        };
        assert_eq!(banner(&facts, false), case.output["plain"], "case {}", case.index);
        assert_eq!(banner(&facts, true), case.output["ansi"], "case {}", case.index);
    }
}

fn settings(input: &Value) -> Settings {
    let (config, screen) = (&input["config"], &input["config"]["screen"]);
    let text = |value: &Value| value.as_str().expect("a text").to_owned();
    let languages = config["allowed_languages"].as_array().map(|list| list.iter().map(text).collect());
    // As the original wrote it: with the home folder and with the separators of Windows.
    let output_dir = text(&screen["output_dir"]).replace('~', &text(&input["home"])).replace('/', "\\");
    Settings {
        hotkey: text(&config["hotkey"]),
        command_hotkey: text(&config["command_hotkey"]),
        focus_lock_hotkey: text(&config["focus_lock_hotkey"]),
        focus_lock_auto_enable: config["focus_lock_auto_enable"] == true,
        language: Some(text(&config["language"])).filter(|language| language != "auto"),
        allowed_languages: languages.unwrap_or_default(),
        input_sample_rate: config["input_sample_rate"].as_u64().and_then(|rate| rate.try_into().ok()),
        model_size: text(&config["model_size"]),
        screen: ScreenSettings {
            enabled: screen["enabled"] == true,
            video_hotkey: text(&screen["video_hotkey"]),
            screenshot_hotkey: text(&screen["screenshot_hotkey"]),
            screenshot_edit_hotkey: text(&screen["screenshot_edit_hotkey"]),
            output_dir: PathBuf::from(output_dir),
            ..ScreenSettings::default()
        },
        ..Settings::default()
    }
}

/// Not every system has a tray, and nobody knows the library that found no device.
const NEW_TEXTS: [(&str, &str); 2] = [
    (
        "Pick one at runtime from the\ntray's Microphone menu.",
        "On Windows the tray menu\nchanges it at runtime.",
    ),
    ("No input devices reported by PortAudio/sounddevice.", "No microphones found."),
];

#[test]
fn recorded_device_tables_look_the_same() {
    let tables = tool_fixtures::document(CRATE_FOLDER, "print_input_devices")["tables"].take();
    for case in tool_fixtures::load(CRATE_FOLDER, "print_input_devices") {
        let configured = match &case.input["config_input_device"] {
            Value::Null => DeviceReference::SystemDefault,
            Value::String(name) => DeviceReference::Name(name.clone()),
            index => DeviceReference::Index(index.as_i64().unwrap()),
        };
        let devices = devices(&tables[case.input["table"].as_str().unwrap()]);
        let recorded = case.output.as_str().unwrap();
        let expected = NEW_TEXTS.iter().fold(recorded.to_owned(), |text, (old, new)| text.replace(old, new));
        assert_eq!(device_table(&devices, &configured), expected, "case {}", case.index);
    }
}

/// The devices of a recorded computer that can record.
fn devices(table: &Value) -> Vec<InputDevice> {
    let default_input = table["default_input"].as_i64().expect("an index");
    let device = |(index, device): (i64, &Value)| InputDevice {
        index,
        name: device["name"].as_str().expect("a name").to_owned(),
        host_api: host_api(table, device).to_owned(),
        channels: device["max_input_channels"]
            .as_u64()
            .and_then(|count| count.try_into().ok())
            .expect("a count"),
        default_sample_rate: device["default_samplerate"].as_f64().expect("a rate"),
        is_default: index == default_input,
    };
    let list = table["devices"].as_array().expect("a list");
    (0..).zip(list).map(device).filter(|device| device.channels > 0).collect()
}

fn host_api<'a>(table: &'a Value, device: &Value) -> &'a str {
    let index = device["hostapi"].as_u64().and_then(|index| usize::try_from(index).ok()).expect("an index");
    table["hostapis"][index].as_str().expect("a name")
}
