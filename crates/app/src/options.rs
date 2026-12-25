//! What the services get from the settings.

use std::path::PathBuf;

use tool_audio::AudioOptions;
use tool_core::config::Settings;
use tool_core::device_reference::DeviceReference;
use tool_core::insertion::InsertOptions;
use tool_screen::ScreenOptions;
use tool_speech::{EngineOptions, EnginePrograms};

/// `device` counts, not the microphone of the settings.
pub fn audio(settings: &Settings, device: DeviceReference) -> AudioOptions {
    AudioOptions {
        device,
        sample_rate: settings.sample_rate,
        input_sample_rate: settings.input_sample_rate,
        keepalive: settings.input_keepalive,
    }
}

pub fn insertion(settings: &Settings) -> InsertOptions {
    InsertOptions { mode: settings.insert_mode, paste_hotkey: settings.paste_hotkey.clone() }
}

pub fn recognition(settings: &Settings, programs: EnginePrograms) -> EngineOptions {
    EngineOptions {
        programs,
        model: settings.model_size.clone(),
        device: settings.device.clone(),
        compute_type: settings.compute_type.clone(),
        beam_size: settings.beam_size,
        language: settings.language.clone(),
        allowed_languages: settings.allowed_languages.clone(),
        command_language: settings.command_language.clone(),
        error_log: None,
    }
}

pub fn screen(settings: &Settings, ffmpeg: Option<PathBuf>) -> ScreenOptions {
    ScreenOptions {
        output_folder: settings.screen.output_dir.clone(),
        frame_rate: settings.screen.video_fps,
        ffmpeg,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use tool_core::config::{self, InsertMode};
    use tool_core::speech::LanguageRequest;

    use super::*;

    /// Every key, with a value that is neither the default nor that of another key of the same type: so each mix-up
    /// shows. Only the switches have too few values for that.
    const CONFIG: &str = "
hotkey: f1
command_hotkey: f2
focus_lock_hotkey: f3
command_language: de
language: fr
allowed_languages: [it, es]
focus_lock_auto_enable: true
sound_feedback: false
input_device: Headset
input_sample_rate: 48000
input_keepalive_ms: 7000
model_size: small
device: cpu
compute_type: int8
beam_size: 3
sample_rate: 22050
min_duration: 0.25
insert_mode: clipboard
paste_hotkey: shift_insert
endpoint_monitor_path: addresses.json
screen:
  enabled: false
  video_hotkey: f4
  screenshot_hotkey: f5
  screenshot_edit_hotkey: f6
  video_fps: 24
  output_dir: captures
";

    fn settings() -> Settings {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.yaml");
        fs::write(&path, CONFIG).unwrap();
        config::load(&path).unwrap()
    }

    #[test]
    fn every_setting_reaches_its_service() {
        let settings = settings();

        let expected = AudioOptions {
            device: DeviceReference::Name("Headset".to_owned()),
            sample_rate: 22_050,
            input_sample_rate: Some(48_000),
            keepalive: Duration::from_secs(7),
        };
        assert_eq!(audio(&settings, settings.input_device.clone()), expected);

        let InsertOptions { mode, paste_hotkey } = insertion(&settings);
        assert_eq!((mode, paste_hotkey.as_str()), (InsertMode::Clipboard, "shift_insert"));

        let programs = EnginePrograms { cuda: Some("for the card".into()), cpu: "for the processor".into() };
        let expected = EngineOptions {
            programs: programs.clone(),
            model: "small".to_owned(),
            device: "cpu".to_owned(),
            compute_type: "int8".to_owned(),
            beam_size: 3,
            language: Some("fr".to_owned()),
            allowed_languages: vec!["it".to_owned(), "es".to_owned()],
            command_language: LanguageRequest::Forced("de".to_owned()),
            error_log: None,
        };
        assert_eq!(recognition(&settings, programs), expected);

        let ffmpeg = Some(PathBuf::from("ffmpeg"));
        let expected =
            ScreenOptions { output_folder: "captures".into(), frame_rate: 24.0, ffmpeg: ffmpeg.clone() };
        assert_eq!(screen(&settings, ffmpeg), expected);
    }
}
