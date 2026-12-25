//! How people name a microphone in `config.yaml`, in the menu and in the file that remembers their choice.

use serde_json::Value;
use tool_core::device_reference::DeviceReference;
use tool_core::text::collapse_spaces;
use tool_fixtures::{Case, document, load};

#[test]
fn spaces_in_names_replay_recorded_cases() {
    for Case { index, input, output } in load(env!("CARGO_MANIFEST_DIR"), "normalize_name") {
        assert_eq!(collapse_spaces(input.as_str().unwrap()), output, "case {index}");
    }
}

#[test]
fn references_replay_recorded_cases() {
    const CHANGED: &[(usize, &str)] = &[
        (31, "digits of other scripts are part of a name"),
        (32, "digits of other scripts are part of a name"),
        (33, "a number that no device list can reach is a name"),
        (34, "the configuration refuses a truth value"),
        (35, "the configuration refuses a truth value"),
    ];
    let cases = document(env!("CARGO_MANIFEST_DIR"), "normalize_device_ref")["cases"].take();
    for (index, case) in cases.as_array().unwrap().iter().enumerate() {
        if CHANGED.iter().any(|(changed, _reason)| *changed == index) {
            continue;
        }
        let text = match &case["input"] {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            number => number.to_string(),
        };
        let expected = match case.get("output") {
            Some(Value::Null) => DeviceReference::SystemDefault,
            Some(Value::String(name)) => DeviceReference::Name(name.clone()),
            Some(number) => DeviceReference::Index(number.as_i64().unwrap()),
            // The recorded program crashed here.
            None => DeviceReference::Name(text.clone()),
        };
        assert_eq!(DeviceReference::parse(&text), expected, "case {index}");
    }
}

#[test]
fn unusual_numbers_are_names() {
    for text in ["٣", "１２", "99999999999999999999"] {
        assert_eq!(DeviceReference::parse(text), DeviceReference::Name(text.to_owned()), "{text}");
    }
}
