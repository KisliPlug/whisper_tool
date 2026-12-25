//! Turns recorded cases into the types of this crate.

use serde_json::Value;
use tool_core::audio_input::InputDevice;
use tool_core::device_reference::DeviceReference;
use tool_fixtures::Case;

use crate::devices::DeviceRow;

/// Replays a file of this crate.
pub(crate) fn replay(name: &str, changed: &[(usize, &str)], check: impl FnMut(Case)) {
    tool_fixtures::replay(env!("CARGO_MANIFEST_DIR"), name, changed, check);
}

pub(crate) fn number(value: &Value) -> f64 {
    match value.as_str() {
        None => value.as_f64().unwrap(),
        Some("NaN") => f64::NAN,
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        Some(text) => panic!("{text} is not a number"),
    }
}

pub(crate) fn samples(value: &Value) -> Vec<f32> {
    value.as_array().unwrap().iter().map(|sample| number(sample) as f32).collect()
}

pub(crate) fn reference(value: &Value) -> DeviceReference {
    match value {
        Value::Null => DeviceReference::SystemDefault,
        // The recorded program counted `true` as 1. The configuration refuses it now.
        Value::Bool(index) => DeviceReference::Index((*index).into()),
        Value::String(text) => DeviceReference::parse(text),
        _ => DeviceReference::Index(value.as_i64().unwrap()),
    }
}

/// The microphones in a table of everything that the audio library reports.
pub(crate) fn microphones_in(table: &Value) -> Vec<InputDevice> {
    let has_default = table["default_error"].is_null();
    let default = table["default_input"].as_i64().filter(|_| has_default);
    let host_api = |row: &Value| {
        let position = row["hostapi"].as_u64()? as usize;
        table["hostapis"][position].as_str().map(str::to_owned)
    };
    let rows = table["devices"].as_array().unwrap().iter().zip(0..);
    let rows = rows.map(|(row, index)| DeviceRow {
        index,
        name: row["name"].as_str().unwrap_or_default().to_owned(),
        host_api: host_api(row).unwrap_or_default(),
        max_input_channels: row["max_input_channels"].as_i64().unwrap_or_default() as i32,
        default_sample_rate: row["default_samplerate"].as_f64().unwrap_or_default(),
        is_default: default == Some(index),
    });
    rows.filter_map(DeviceRow::into_input_device).collect()
}
