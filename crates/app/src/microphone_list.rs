//! `--list-input-devices`: shows which names `input_device` in `config.yaml` may have.

use std::sync::Arc;

use tool_audio::AudioService;
use tool_core::audio_input::AudioInput;
use whisper_tool::console::device_table;
use whisper_tool::options;

use crate::launch::Place;
use crate::print::ErrorOutput;

/// The table with all microphones of this computer.
pub(crate) fn microphone_list(place: &Place) -> Result<String, String> {
    let settings = place.settings()?;
    let options = options::audio(&settings, settings.input_device.clone());
    let audio = AudioService::new(options, Arc::default(), Arc::new(ErrorOutput));
    let devices = audio.devices().map_err(|error| error.to_string())?;
    Ok(device_table(&devices, &settings.input_device))
}
