//! Reading and checking `config.yaml`.

mod error;
mod settings;
mod values;
mod yaml;

use std::path::Path;
use std::{fs, io};

pub use error::ConfigError;
pub use settings::{InsertMode, ScreenSettings, Settings};

use values::{
    COMMAND_LANGUAGE, COUNT, DEVICE, FRAME_RATE, INSERT_MODE, Kind, LANGUAGE, LANGUAGES, MILLISECONDS, PATH,
    SAMPLE_RATE_OF_DEVICE, SECONDS, SWITCH, TEXT,
};
use yaml::{Mapping, Node};

/// Reads the settings. A missing file means the default ones.
pub fn load(path: &Path) -> Result<Settings, ConfigError> {
    match fs::read(path) {
        Ok(content) => read(path, &content),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(reason) => Err(ConfigError::Unreadable { path: path.to_owned(), reason }),
    }
}

fn read(path: &Path, content: &[u8]) -> Result<Settings, ConfigError> {
    let malformed = |reason| ConfigError::Malformed { path: path.to_owned(), reason };
    let text = str::from_utf8(content)
        .map_err(|error| malformed(format!("the file must be saved as UTF-8 ({error})")))?;
    let document = yaml::parse(text).map_err(malformed)?;
    let mut keys = document
        .into_mapping()
        .map_err(|found| malformed(format!("expected lines such as `hotkey: \"f21\"`, got {found}")))?;
    let screen = keys.remove("screen").unwrap_or(Node::Null);
    let screen =
        screen.into_mapping().map_err(|found| wrong_value("screen".to_owned(), "a group of keys", &found))?;
    settings(&Section { prefix: "", keys }, &Section { prefix: "screen.", keys: screen })
}

fn wrong_value(key: String, expected: &'static str, found: &Node) -> ConfigError {
    ConfigError::WrongValue { key, expected, found: found.to_string() }
}

struct Section {
    /// Stands before the keys in error messages.
    prefix: &'static str,
    keys: Mapping,
}

impl Section {
    /// The value of a key, or the default if the file does not contain the key.
    fn get<T>(&self, key: &str, kind: &Kind<T>, default: T) -> Result<T, ConfigError> {
        let Some(node) = self.keys.get(key) else { return Ok(default) };
        (kind.read)(node).map_err(|found| wrong_value(format!("{}{key}", self.prefix), kind.expected, found))
    }
}

/// Unknown keys are ignored, so that older and newer files work, too.
fn settings(top: &Section, screen: &Section) -> Result<Settings, ConfigError> {
    let default = Settings::default();
    Ok(Settings {
        hotkey: top.get("hotkey", &TEXT, default.hotkey)?,
        command_hotkey: top.get("command_hotkey", &TEXT, default.command_hotkey)?,
        focus_lock_hotkey: top.get("focus_lock_hotkey", &TEXT, default.focus_lock_hotkey)?,
        command_language: top.get("command_language", &COMMAND_LANGUAGE, default.command_language)?,
        language: top.get("language", &LANGUAGE, default.language)?,
        allowed_languages: top.get("allowed_languages", &LANGUAGES, default.allowed_languages)?,
        focus_lock_auto_enable: top.get("focus_lock_auto_enable", &SWITCH, default.focus_lock_auto_enable)?,
        sound_feedback: top.get("sound_feedback", &SWITCH, default.sound_feedback)?,
        input_device: top.get("input_device", &DEVICE, default.input_device)?,
        input_sample_rate: top.get("input_sample_rate", &SAMPLE_RATE_OF_DEVICE, default.input_sample_rate)?,
        input_keepalive: top.get("input_keepalive_ms", &MILLISECONDS, default.input_keepalive)?,
        model_size: top.get("model_size", &TEXT, default.model_size)?,
        device: top.get("device", &TEXT, default.device)?,
        compute_type: top.get("compute_type", &TEXT, default.compute_type)?,
        beam_size: top.get("beam_size", &COUNT, default.beam_size)?,
        sample_rate: top.get("sample_rate", &COUNT, default.sample_rate)?,
        min_duration: top.get("min_duration", &SECONDS, default.min_duration)?,
        insert_mode: top.get("insert_mode", &INSERT_MODE, default.insert_mode)?,
        paste_hotkey: top.get("paste_hotkey", &TEXT, default.paste_hotkey)?,
        endpoint_monitor_path: top.get("endpoint_monitor_path", &PATH, default.endpoint_monitor_path)?,
        screen: screen_settings(screen, default.screen)?,
    })
}

fn screen_settings(screen: &Section, default: ScreenSettings) -> Result<ScreenSettings, ConfigError> {
    Ok(ScreenSettings {
        enabled: screen.get("enabled", &SWITCH, default.enabled)?,
        video_hotkey: screen.get("video_hotkey", &TEXT, default.video_hotkey)?,
        screenshot_hotkey: screen.get("screenshot_hotkey", &TEXT, default.screenshot_hotkey)?,
        screenshot_edit_hotkey: screen.get(
            "screenshot_edit_hotkey",
            &TEXT,
            default.screenshot_edit_hotkey,
        )?,
        video_fps: screen.get("video_fps", &FRAME_RATE, default.video_fps)?,
        output_dir: screen.get("output_dir", &PATH, default.output_dir)?,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use super::*;
    use crate::device_reference::DeviceReference;
    use crate::paths::expand_user;
    use crate::speech::LanguageRequest;

    fn read_text(text: &str) -> Result<Settings, ConfigError> {
        read(Path::new("config.yaml"), text.as_bytes())
    }

    fn error_of(text: &str) -> String {
        read_text(text).unwrap_err().to_string()
    }

    /// A file next to the program.
    fn shipped(name: &str) -> String {
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(name)).unwrap()
    }

    /// All keys of a configuration. Those of a group get its name as in the README.
    fn keys(text: &str) -> BTreeSet<String> {
        let mut keys = yaml::parse(text).unwrap().into_mapping().unwrap();
        let screen = keys.remove("screen").unwrap().into_mapping().unwrap();
        let screen = screen.into_keys().map(|key| format!("screen.{key}"));
        keys.into_keys().chain(screen).collect()
    }

    #[test]
    fn the_readme_lists_every_key_with_its_default() {
        let readme = shipped("README.md");
        let rows = readme.lines().skip_while(|line| *line != "| Key | Default | Meaning |").skip(2);
        let key_and_default = rows.map_while(|row| {
            let mut code = row.split('`').skip(1).step_by(2);
            code.next().zip(code.next())
        });
        let table: Vec<_> = key_and_default.collect();
        for (key, default) in &table {
            let text = match key.strip_prefix("screen.") {
                Some(key) => format!("screen: {{{key}: {default}}}"),
                None => format!("{key}: {default}"),
            };
            assert_eq!(read_text(&text).unwrap(), Settings::default(), "{text}");
        }
        let listed: BTreeSet<_> = table.into_iter().map(|(key, _)| key.to_owned()).collect();
        assert_eq!(listed, keys(&shipped("config.yaml")));
    }

    #[test]
    fn a_wrong_value_is_named_with_its_key() {
        let errors = [
            ("sound_feedback: \"false\"", "sound_feedback: expected true or false, got \"false\""),
            ("hotkey: 21", "hotkey: expected text in quotes, got 21"),
            ("hotkey:", "hotkey: expected text in quotes, got null"),
            ("beam_size: 0", "beam_size: expected a whole number above 0, got 0"),
            ("beam_size: 1.5", "beam_size: expected a whole number above 0, got 1.5"),
            ("sample_rate: 4294967296", "sample_rate: expected a whole number above 0, got 4294967296"),
            ("min_duration: .inf", "min_duration: expected a number of seconds, got .inf"),
            ("insert_mode: paste", "insert_mode: expected typing or clipboard, got \"paste\""),
            (
                "allowed_languages: [en, no]",
                "allowed_languages: expected a list of language codes in quotes, got no",
            ),
            ("endpoint_monitor_path: null", "endpoint_monitor_path: expected a path in quotes, got null"),
            ("screen: on", "screen: expected a group of keys, got on"),
            ("screen: {enabled: 1}", "screen.enabled: expected true or false, got 1"),
            (
                "screen: {video_fps: 0}",
                "screen.video_fps: expected a number of pictures per second above 0, got 0",
            ),
        ];
        for (text, error) in errors {
            assert_eq!(error_of(text), error);
        }
    }

    #[test]
    fn a_file_that_makes_no_sense_is_named_with_the_place() {
        assert_eq!(
            error_of("hotkey: f1\n---\n"),
            "config.yaml: line 2, column 1: only one document is allowed, a second one begins here"
        );
        assert_eq!(
            error_of("just words"),
            "config.yaml: expected lines such as `hotkey: \"f21\"`, got \"just words\""
        );
        let error = read(Path::new("config.yaml"), b"hotkey: \xff").unwrap_err().to_string();
        assert!(error.starts_with("config.yaml: the file must be saved as UTF-8 ("), "{error}");
    }

    #[test]
    fn a_folder_instead_of_a_file_is_an_error() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(matches!(load(folder), Err(ConfigError::Unreadable { .. })));
    }

    #[test]
    fn the_sample_rate_of_the_microphone_may_be_automatic_or_in_quotes() {
        let rates = [
            ("null", None),
            ("''", None),
            ("AUTO", None),
            ("' Default '", None),
            ("48000", Some(48_000)),
            ("44100.7", Some(44_100)),
            ("' 48000 '", Some(48_000)),
            ("'44100.0'", Some(44_100)),
            ("'4.41e4'", Some(44_100)),
            ("'48_000'", Some(48_000)),
        ];
        for (text, rate) in rates {
            let settings = read_text(&format!("input_sample_rate: {text}")).unwrap();
            assert_eq!(settings.input_sample_rate, rate, "{text}");
        }
        for text in ["0", "-1", "'0'", "0.5", "48k", "'none'", "'48,000'", "'nan'", "'inf'", "true", "false"]
        {
            assert!(
                error_of(&format!("input_sample_rate: {text}")).starts_with("input_sample_rate: "),
                "{text}"
            );
        }
    }

    #[test]
    fn commands_can_have_their_own_language() {
        for (text, language) in [
            ("null", LanguageRequest::Configured),
            ("''", LanguageRequest::Configured),
            ("auto", LanguageRequest::Automatic),
            ("' AUTO '", LanguageRequest::Automatic),
            ("' EN '", LanguageRequest::Forced("en".to_owned())),
        ] {
            let settings = read_text(&format!("command_language: {text}")).unwrap();
            assert_eq!(settings.command_language, language, "{text}");
        }
    }

    #[test]
    fn languages_are_tidied() {
        for text in ["null", "''", "auto", "' AUTO '"] {
            assert_eq!(read_text(&format!("language: {text}")).unwrap().language, None, "{text}");
        }
        assert_eq!(read_text("language: ' RU '").unwrap().language.as_deref(), Some("ru"));
        let lists: [(&str, &[&str]); 5] = [
            ("null", &[]),
            ("[]", &[]),
            ("de", &["de"]),
            ("[Ru, '', auto, en, ru]", &["ru", "en", "ru"]),
            ("auto", &[]),
        ];
        for (text, codes) in lists {
            assert_eq!(
                read_text(&format!("allowed_languages: {text}")).unwrap().allowed_languages,
                codes,
                "{text}"
            );
        }
    }

    #[test]
    fn a_microphone_has_a_name_or_a_number() {
        let devices = [
            ("null", DeviceReference::SystemDefault),
            ("12", DeviceReference::Index(12)),
            ("'12'", DeviceReference::Index(12)),
            ("HP 320", DeviceReference::Name("HP 320".to_owned())),
        ];
        for (text, device) in devices {
            assert_eq!(read_text(&format!("input_device: {text}")).unwrap().input_device, device, "{text}");
        }
        for text in ["true", "1.5", "[1, 2]"] {
            assert!(
                error_of(&format!("input_device: {text}")).starts_with("input_device: expected a "),
                "{text}"
            );
        }
    }

    #[test]
    fn the_microphone_stays_open_for_whole_milliseconds() {
        for (text, milliseconds) in [("1500.9", 1500), ("0", 0), ("-5", 0), ("1.0e+30", u64::MAX)] {
            let settings = read_text(&format!("input_keepalive_ms: {text}")).unwrap();
            assert_eq!(settings.input_keepalive, Duration::from_millis(milliseconds), "{text}");
        }
    }

    #[test]
    fn paths_may_begin_in_the_home_folder() {
        let settings = read_text("endpoint_monitor_path: ~/a.json\nscreen: {output_dir: ~/b}").unwrap();
        assert_eq!(settings.endpoint_monitor_path, expand_user("~/a.json"));
        assert_eq!(settings.screen.output_dir, expand_user("~/b"));
    }
}
