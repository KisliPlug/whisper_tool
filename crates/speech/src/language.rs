//! Which languages a phrase may be in.

use tool_core::speech::{LanguageRequest, RecognitionError};

/// All languages that a multilingual model can tell apart.
pub const KNOWN_CODES: [&str; 100] = [
    "af", "am", "ar", "as", "az", "ba", "be", "bg", "bn", "bo", "br", "bs", "ca", "cs", "cy", "da", "de",
    "el", "en", "es", "et", "eu", "fa", "fi", "fo", "fr", "gl", "gu", "ha", "haw", "he", "hi", "hr", "ht",
    "hu", "hy", "id", "is", "it", "ja", "jw", "ka", "kk", "km", "kn", "ko", "la", "lb", "ln", "lo", "lt",
    "lv", "mg", "mi", "mk", "ml", "mn", "mr", "ms", "mt", "my", "ne", "nl", "nn", "no", "oc", "pa", "pl",
    "ps", "pt", "ro", "ru", "sa", "sd", "si", "sk", "sl", "sn", "so", "sq", "sr", "su", "sv", "sw", "ta",
    "te", "tg", "th", "tk", "tl", "tr", "tt", "uk", "ur", "uz", "vi", "yi", "yo", "zh", "yue",
];

/// Refuses a code that no model knows. The error names the key.
pub fn check_code(key: &str, code: &str) -> Result<(), String> {
    if is_known(code) {
        Ok(())
    } else {
        Err(format!("{key}: expected auto or a language code such as \"en\", got {code:?}"))
    }
}

fn is_known(code: &str) -> bool {
    KNOWN_CODES.contains(&code)
}

/// The languages of the configuration, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageRules {
    language: Option<String>,
    allowed: Vec<String>,
}

impl LanguageRules {
    /// Takes the values of `language` and `allowed_languages`. Without `language` the allowed ones compete,
    /// and without these all.
    pub fn new(language: Option<&str>, allowed_languages: &[String]) -> Result<Self, String> {
        if let Some(code) = language {
            check_code("language", code)?;
        }
        let mut allowed: Vec<String> = Vec::new();
        for code in allowed_languages {
            check_code("allowed_languages", code)?;
            if !allowed.contains(code) {
                allowed.push(code.clone());
            }
        }
        Ok(Self { language: language.map(str::to_owned), allowed })
    }

    /// The languages a phrase may be in. Without an entry it may be any.
    pub fn candidates(&self, request: &LanguageRequest) -> Result<Vec<String>, RecognitionError> {
        let language = match request {
            LanguageRequest::Configured => self.language.as_ref(),
            LanguageRequest::Automatic => None,
            LanguageRequest::Forced(code) => Some(code),
        };
        match language {
            None => Ok(self.allowed.clone()),
            Some(code) if is_known(code) => Ok(vec![code.clone()]),
            Some(code) => Err(RecognitionError(format!("unknown language {code:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(language: Option<&str>, allowed: &[&str]) -> Result<LanguageRules, String> {
        let allowed: Vec<String> = allowed.iter().map(ToString::to_string).collect();
        LanguageRules::new(language, &allowed)
    }

    #[test]
    fn a_wrong_code_is_an_error_that_names_the_key() {
        assert_eq!(
            rules(Some("Russian"), &["ru"]).unwrap_err(),
            r#"language: expected auto or a language code such as "en", got "Russian""#
        );
        assert_eq!(
            rules(None, &["ru", "en-US"]).unwrap_err(),
            r#"allowed_languages: expected auto or a language code such as "en", got "en-US""#
        );
    }

    #[test]
    fn one_allowed_language_is_the_only_candidate() {
        let rules = rules(None, &["ru", "ru"]).unwrap();
        assert_eq!(rules.candidates(&LanguageRequest::Configured), Ok(vec!["ru".into()]));
    }

    #[test]
    fn an_unknown_language_fails_before_anything_is_sent() {
        let rules = rules(Some("ru"), &["ru", "en"]).unwrap();
        let error = rules.candidates(&LanguageRequest::Forced("klingon".into())).unwrap_err();
        assert_eq!(error.0, r#"unknown language "klingon""#);
    }
}
