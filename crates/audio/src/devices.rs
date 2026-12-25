//! Microphones as the user knows them, and the order in which they are tried.

use std::ffi::c_int;

use tool_core::audio_input::InputDevice;
use tool_core::device_reference::DeviceReference;
use tool_core::text::{collapse_spaces, quoted};

/// Every microphone exists once in each host API. MME and DirectSound accept any sample rate, WASAPI only
/// one. The others come last: WDM-KS wants the driver for itself.
const PREFERRED_HOST_APIS: [&str; 3] = ["MME", "Windows DirectSound", "Windows WASAPI"];

/// One line of the device list as the audio library reports it.
pub(crate) struct DeviceRow {
    pub(crate) index: i64,
    pub(crate) name: String,
    pub(crate) host_api: String,
    pub(crate) max_input_channels: c_int,
    pub(crate) default_sample_rate: f64,
    pub(crate) is_default: bool,
}

impl DeviceRow {
    /// `None` for a device that only plays sound.
    pub(crate) fn into_input_device(self) -> Option<InputDevice> {
        let channels = u32::try_from(self.max_input_channels).ok().filter(|channels| *channels > 0)?;
        Some(InputDevice {
            index: self.index,
            // Some Bluetooth devices have line breaks in their names.
            name: collapse_spaces(&self.name),
            host_api: collapse_spaces(&self.host_api),
            channels,
            default_sample_rate: self.default_sample_rate.trunc(),
            is_default: self.is_default,
        })
    }
}

/// Why a microphone is worth a try, the best reason first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Reason {
    Requested,
    SystemDefault,
    BetterThanNothing,
}

impl Reason {
    fn to_try(device: &InputDevice, reference: &DeviceReference) -> Self {
        let follows_system = *reference == DeviceReference::SystemDefault;
        if device.matches(reference) || (follows_system && device.is_default) {
            Self::Requested
        } else if device.is_default {
            Self::SystemDefault
        } else {
            Self::BetterThanNothing
        }
    }
}

/// All microphones with the reason to try them, in the order in which they are tried.
///
/// The configured microphone is only a wish. A missing or busy one must not prevent a dictation.
pub(crate) fn candidates<'list>(
    reference: &DeviceReference,
    devices: &'list [InputDevice],
) -> Vec<(Reason, &'list InputDevice)> {
    let mut candidates: Vec<_> =
        devices.iter().map(|device| (Reason::to_try(device, reference), device)).collect();
    candidates.sort_by_key(|(reason, device)| (*reason, host_api_rank(&device.host_api), device.index));
    candidates
}

fn host_api_rank(host_api: &str) -> usize {
    let position = PREFERRED_HOST_APIS.iter().position(|preferred| *preferred == host_api);
    position.unwrap_or(PREFERRED_HOST_APIS.len())
}

/// The name of a microphone and the host API through which it is used.
pub(crate) fn label(device: &InputDevice) -> String {
    if device.host_api.is_empty() {
        return device.name.clone();
    }
    format!("{} · {}", device.name, device.host_api)
}

/// The label of the microphone that a wish leads to, or else the wish itself.
pub(crate) fn wish_label(reference: &DeviceReference, devices: &[InputDevice]) -> String {
    let candidates = candidates(reference, devices);
    let best = candidates.iter().find(|(_, device)| device.matches(reference));
    match (best, reference) {
        (Some((_, device)), _) => label(device),
        (None, DeviceReference::SystemDefault) => "system default".to_owned(),
        (None, DeviceReference::Index(index)) => index.to_string(),
        (None, DeviceReference::Name(name)) => name.clone(),
    }
}

/// A wish as it is written in the log.
pub(crate) fn log_text(reference: &DeviceReference) -> String {
    match reference {
        DeviceReference::SystemDefault => "None".to_owned(),
        DeviceReference::Index(index) => index.to_string(),
        DeviceReference::Name(name) => quoted(name),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use tool_fixtures::{Case, document};

    use super::*;
    use crate::fixtures::{microphones_in, reference, replay};

    fn tables(name: &str, key: &str) -> Value {
        document(env!("CARGO_MANIFEST_DIR"), name)[key].take()
    }

    /// A device list as the recorded program handed it on.
    fn pool(rows: &Value) -> Vec<InputDevice> {
        let device = |row: &Value| InputDevice {
            index: row["index"].as_i64().unwrap(),
            name: row["name"].as_str().unwrap().to_owned(),
            host_api: row["hostapi"].as_str().unwrap().to_owned(),
            channels: row["max_input_channels"].as_u64().unwrap() as u32,
            default_sample_rate: row["default_samplerate"].as_f64().unwrap(),
            is_default: row["is_default"].as_bool().unwrap(),
        };
        rows.as_array().unwrap().iter().map(device).collect()
    }

    fn indexes<'list>(devices: impl Iterator<Item = &'list InputDevice>) -> Vec<i64> {
        devices.map(|device| device.index).collect()
    }

    fn recorded_indexes(value: &Value) -> Vec<i64> {
        value.as_array().unwrap().iter().map(|index| index.as_i64().unwrap()).collect()
    }

    #[test]
    fn device_list_and_labels_replay_recorded_cases() {
        replay("list_input_devices", &[], |Case { index, input, output }| {
            let devices = microphones_in(&input);
            assert_eq!(devices, pool(&output), "case {index}");
            for (device, row) in devices.iter().zip(output.as_array().unwrap()) {
                assert_eq!(label(device), row["label"], "case {index}");
            }
        });
    }

    #[test]
    fn matching_microphones_replay_recorded_cases() {
        let pools = tables("match_input_devices", "pools");
        replay("match_input_devices", &[], |Case { index, input, output }| {
            let devices = pool(&pools[input["pool"].as_str().unwrap()]);
            let reference = reference(&input["device"]);
            let candidates = candidates(&reference, &devices);
            let matching =
                candidates.iter().map(|(_, device)| *device).filter(|device| device.matches(&reference));
            assert_eq!(indexes(matching), recorded_indexes(&output), "case {index}");
        });
    }

    #[test]
    fn candidate_order_replays_recorded_cases() {
        let pools = tables("input_device_candidates", "pools");
        replay("input_device_candidates", &[], |Case { index, input, output }| {
            let devices = pool(&pools[input["pool"].as_str().unwrap()]);
            let order = indexes(
                candidates(&reference(&input["device"]), &devices).into_iter().map(|(_, device)| device),
            );
            // The recorded program cut the chain to `limit` devices.
            let limit = usize::try_from(input["limit"].as_i64().unwrap()).unwrap_or(0);
            let shown = if limit == 0 { order.len() } else { limit.min(order.len()) };
            assert_eq!(order[..shown], recorded_indexes(&output), "case {index}");
        });
    }

    #[test]
    fn the_system_default_is_tried_although_the_webcam_exists_four_times() {
        let webcam_pc = &tables("recorder_trace", "tables")["webcam_pc"];
        let devices = microphones_in(webcam_pc);
        let order: Vec<_> = candidates(&DeviceReference::parse("hp 320"), &devices)
            .into_iter()
            .map(|(reason, device)| (reason, device.index))
            .collect();
        let requested = [2, 7, 12, 15].map(|index| (Reason::Requested, index));
        let others = [0, 5, 6, 11, 14].map(|index| (Reason::BetterThanNothing, index));
        assert_eq!(order, [&requested[..], &[(Reason::SystemDefault, 1)], &others].concat());
    }

    #[test]
    fn who_follows_the_system_has_asked_for_its_default() {
        let webcam_pc = &tables("recorder_trace", "tables")["webcam_pc"];
        let devices = microphones_in(webcam_pc);
        let (reason, device) = candidates(&DeviceReference::SystemDefault, &devices)[0];
        assert_eq!((reason, device.index), (Reason::Requested, 1));
    }

    #[test]
    fn wish_label_replays_recorded_cases() {
        let tables = tables("describe_input_device", "tables");
        replay("describe_input_device", &[], |Case { index, input, output }| {
            let devices = microphones_in(&tables[input["table"].as_str().unwrap()]);
            assert_eq!(wish_label(&reference(&input["device"]), &devices), output, "case {index}");
        });
    }

    #[test]
    fn log_text_replays_recorded_cases() {
        replay("selector_repr", &[], |Case { index, input, output }| {
            let reference = match input.as_str() {
                Some(name) => DeviceReference::Name(name.to_owned()),
                None => reference(&input),
            };
            assert_eq!(log_text(&reference), output, "case {index}");
        });
    }
}
