//! The started recognition as the application sees it.

use std::sync::Arc;

use tool_core::speech::{LanguageRequest, RecognitionError, SpeechEngine, SpeechRecognizer, Transcript};

use super::connection::Connection;
use crate::language::LanguageRules;

/// Ends the process when it is dropped.
pub(super) struct ProcessEngine {
    pub(super) connection: Arc<Connection>,
    /// `None` for a model that writes English whatever it hears.
    pub(super) languages: Option<LanguageRules>,
}

impl SpeechRecognizer for ProcessEngine {
    fn transcribe(
        &self,
        samples: &[f32],
        language: &LanguageRequest,
    ) -> Result<Transcript, RecognitionError> {
        let languages = match &self.languages {
            Some(rules) => rules.candidates(language)?,
            None => vec!["en".to_owned()],
        };
        self.connection.transcribe(samples, languages)
    }
}

impl SpeechEngine for ProcessEngine {
    fn stop(&self) {
        self.connection.stop();
    }
}

impl Drop for ProcessEngine {
    fn drop(&mut self) {
        self.connection.stop();
    }
}
