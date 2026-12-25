//! The options, checked before anything is loaded.

use tool_core::speech::LanguageRequest;

use super::EngineOptions;
use crate::language::{LanguageRules, check_code};
use crate::models::{ComputeType, Model};
use crate::protocol::LARGEST_BEAM;

#[derive(Debug)]
pub(super) struct Settings {
    pub(super) model: Model,
    pub(super) compute_type: ComputeType,
    /// The processor takes over when the graphics card cannot be used.
    pub(super) tries_cuda: bool,
    pub(super) beam_size: u32,
    /// `None` for a model that writes English whatever it hears.
    pub(super) languages: Option<LanguageRules>,
}

impl Settings {
    /// The error names the key and what it may contain.
    pub(super) fn check(options: &EngineOptions) -> Result<Self, String> {
        let model = Model::parse(&options.model)?;
        let languages = LanguageRules::new(options.language.as_deref(), &options.allowed_languages)?;
        if let LanguageRequest::Forced(code) = &options.command_language {
            check_code("command_language", code)?;
        }
        Ok(Self {
            compute_type: ComputeType::parse(&options.compute_type)?,
            tries_cuda: tries_cuda(&options.device)?,
            beam_size: checked_beam_size(options.beam_size)?,
            languages: (!model.knows_only_english()).then_some(languages),
            model,
        })
    }
}

fn tries_cuda(device: &str) -> Result<bool, String> {
    match device {
        "auto" | "cuda" => Ok(true),
        "cpu" => Ok(false),
        _ => Err(format!("device: expected auto, cuda or cpu, got {device:?}")),
    }
}

fn checked_beam_size(beam_size: u32) -> Result<u32, String> {
    if (1..=LARGEST_BEAM).contains(&beam_size) {
        Ok(beam_size)
    } else {
        Err(format!("beam_size: expected a number from 1 to {LARGEST_BEAM}, got {beam_size}"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::EnginePrograms;
    use super::*;

    fn options() -> EngineOptions {
        EngineOptions {
            programs: EnginePrograms { cuda: None, cpu: "engine".into() },
            model: "turbo".into(),
            device: "auto".into(),
            compute_type: "float16".into(),
            beam_size: 5,
            language: None,
            allowed_languages: vec!["ru".into(), "en".into()],
            command_language: LanguageRequest::Automatic,
            error_log: None,
        }
    }

    #[test]
    fn a_wrong_option_is_named() {
        type Change = fn(&mut EngineOptions);
        let changes: [(Change, &str); 7] = [
            (|options| options.model = "distil-large-v3".into(), "model_size: "),
            (|options| options.device = "gpu".into(), r#"device: expected auto, cuda or cpu, got "gpu""#),
            (|options| options.compute_type = "int4".into(), "compute_type: "),
            (|options| options.beam_size = 0, "beam_size: expected a number from 1 to 8, got 0"),
            (|options| options.beam_size = 9, "beam_size: expected a number from 1 to 8, got 9"),
            (|options| options.allowed_languages.push("xx".into()), "allowed_languages: "),
            (
                |options| options.command_language = LanguageRequest::Forced("english".into()),
                r#"command_language: expected auto or a language code such as "en", got "english""#,
            ),
        ];
        assert!(Settings::check(&options()).is_ok());
        for (change, expected) in changes {
            let mut options = options();
            change(&mut options);
            let error = Settings::check(&options).unwrap_err();
            assert!(error.starts_with(expected), "{error}");
        }
    }

    #[test]
    fn only_the_device_cpu_leaves_the_graphics_card_alone() {
        for (device, expected) in [("auto", true), ("cuda", true), ("cpu", false)] {
            let settings = Settings::check(&EngineOptions { device: device.into(), ..options() }).unwrap();
            assert_eq!(settings.tries_cuda, expected, "{device}");
        }
    }

    #[test]
    fn an_english_model_has_no_language_to_choose() {
        let settings = Settings::check(&EngineOptions { model: "small.en".into(), ..options() }).unwrap();
        assert_eq!(settings.languages, None);
    }
}
