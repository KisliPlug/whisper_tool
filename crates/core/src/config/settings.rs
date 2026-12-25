//! The settings in the form in which the program uses them.

use std::path::PathBuf;
use std::time::Duration;

use crate::device_reference::DeviceReference;
use crate::paths::expand_user;
use crate::speech::LanguageRequest;

/// Content of `config.yaml`. The default is what counts for a key that the file does not contain.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Held while dictating.
    pub hotkey: String,
    /// Held while speaking a command.
    pub command_hotkey: String,
    /// Tapped to keep other windows from taking the focus, tapped again to allow it.
    pub focus_lock_hotkey: String,
    /// Language of spoken commands.
    pub command_language: LanguageRequest,
    /// Language of dictation. `None`: recognized from the voice.
    pub language: Option<String>,
    /// What the recognition of the language may choose from. Empty: every language of the model.
    pub allowed_languages: Vec<String>,
    /// Whether the focus lock is on from the start.
    pub focus_lock_auto_enable: bool,
    /// Whether beeps tell the beginning and the end of a recording.
    pub sound_feedback: bool,
    pub input_device: DeviceReference,
    /// Samples per second of the microphone. `None`: what suits the device.
    pub input_sample_rate: Option<u32>,
    /// How long the microphone stays open after a recording, so that the next one starts at once.
    pub input_keepalive: Duration,
    pub model_size: String,
    /// `auto`, `cuda` or `cpu`.
    pub device: String,
    /// Number format of the weights, for example `float16`.
    pub compute_type: String,
    pub beam_size: u32,
    /// Samples per second that the recognition gets.
    pub sample_rate: u32,
    /// Shorter recordings are dropped. In seconds.
    pub min_duration: f64,
    pub insert_mode: InsertMode,
    /// The keys that paste, for [`InsertMode::Clipboard`].
    pub paste_hotkey: String,
    pub endpoint_monitor_path: PathBuf,
    pub screen: ScreenSettings,
}

/// How recognized text gets into the active window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertMode {
    /// Character by character.
    Typing,
    /// All at once, with the paste keys of the window.
    Clipboard,
}

/// Section `screen` of `config.yaml`: screenshots and videos.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenSettings {
    pub enabled: bool,
    pub video_hotkey: String,
    pub screenshot_hotkey: String,
    /// Takes a screenshot and opens it in the editor.
    pub screenshot_edit_hotkey: String,
    /// Pictures per second.
    pub video_fps: f64,
    /// Where screenshots, videos and `activity.log` are saved.
    pub output_dir: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "f21".to_owned(),
            command_hotkey: "f19".to_owned(),
            focus_lock_hotkey: "ctrl+f17".to_owned(),
            command_language: LanguageRequest::Forced("en".to_owned()),
            language: None,
            allowed_languages: vec!["ru".to_owned(), "en".to_owned()],
            focus_lock_auto_enable: false,
            sound_feedback: true,
            input_device: DeviceReference::SystemDefault,
            input_sample_rate: None,
            input_keepalive: Duration::from_secs(15),
            model_size: "medium".to_owned(),
            device: "auto".to_owned(),
            compute_type: "float16".to_owned(),
            beam_size: 5,
            sample_rate: 16_000,
            min_duration: 0.5,
            insert_mode: InsertMode::Typing,
            paste_hotkey: "ctrl_v".to_owned(),
            endpoint_monitor_path: PathBuf::from("endpoints.json"),
            screen: ScreenSettings::default(),
        }
    }
}

impl Default for ScreenSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            video_hotkey: "f20".to_owned(),
            screenshot_hotkey: "f17".to_owned(),
            screenshot_edit_hotkey: "f18".to_owned(),
            video_fps: 15.0,
            output_dir: expand_user("~/Documents/records"),
        }
    }
}
