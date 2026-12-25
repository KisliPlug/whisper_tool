//! From a recording to its text, whichever models do the work.

use std::time::Instant;

use tool_core::speech::{RecognitionError, SAMPLE_RATE, Timings, Transcript};

/// Removes silence before the speech model sees a recording. In silence that model invents words.
pub trait SilenceCutter {
    /// The speech in the recording. Empty when nobody speaks.
    fn cut(&mut self, recording: &[f32]) -> Result<Vec<f32>, RecognitionError>;
}

/// Turns speech into text.
pub trait SpeechModel {
    /// The language of a model that writes only this one, whatever it hears.
    fn only_language(&self) -> Option<&str>;

    /// The text in pieces, as the model divides it.
    fn decode(&mut self, speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError>;

    /// Like `decode`, but when the model has heard the beginning, `goes_on` gets how probable each language is that
    /// the model knows. If it returns `false`, the model stops, and there is no text.
    fn decode_if(
        &mut self,
        speech: &[f32],
        language: &str,
        goes_on: &mut dyn FnMut(Vec<(String, f32)>) -> bool,
    ) -> Result<Option<Vec<String>>, RecognitionError>;
}

/// Every model knows this language.
const COMMON: &str = "en";

pub struct PhraseRecognizer<C, M> {
    silence_cutter: C,
    speech_model: M,
    /// Of the last phrase for which there was a choice.
    last_language: Option<String>,
}

struct Language {
    code: String,
    /// Known when there was a choice.
    probability: Option<f64>,
}

impl<C: SilenceCutter, M: SpeechModel> PhraseRecognizer<C, M> {
    pub fn new(silence_cutter: C, speech_model: M) -> Self {
        Self { silence_cutter, speech_model, last_language: None }
    }

    /// Of several languages the most probable one is used, and without any the most probable of all.
    pub fn transcribe(
        &mut self,
        recording: &[f32],
        languages: &[String],
    ) -> Result<Transcript, RecognitionError> {
        let mut timings = Timings::default();
        let started = Instant::now();
        let speech = self.silence_cutter.cut(recording)?;
        timings.silence_cutting = milliseconds_since(started);
        if speech.is_empty() {
            return Ok(Transcript { timings, ..Transcript::default() });
        }
        let started = Instant::now();
        let (language, pieces) = match self.certain_language(languages) {
            Some(code) => {
                let pieces = self.speech_model.decode(&speech, &code)?;
                (Language { code, probability: None }, pieces)
            }
            None => self.decode_in_most_probable(&speech, languages, &mut timings)?,
        };
        timings.decoding = milliseconds_since(started) - timings.language_detection;
        Ok(Transcript {
            text: join(&pieces),
            language: Some(language.code),
            probability: language.probability,
            speech_seconds: speech.len() as f64 / f64::from(SAMPLE_RATE),
            timings,
        })
    }

    fn certain_language(&self, allowed: &[String]) -> Option<String> {
        match (self.speech_model.only_language(), allowed) {
            (Some(only), _) => Some(only.to_owned()),
            (None, [only]) => Some(only.clone()),
            _ => None,
        }
    }

    /// The model needs most of the time to hear the speech. So it does not hear it for the language first: it begins
    /// with the expected one, and it begins again only when it has heard another one.
    fn decode_in_most_probable(
        &mut self,
        speech: &[f32],
        allowed: &[String],
        timings: &mut Timings,
    ) -> Result<(Language, Vec<String>), RecognitionError> {
        let started = Instant::now();
        let expected = self.expected_language(allowed);
        let mut language = Language { code: expected.clone(), probability: None };
        let pieces = self.speech_model.decode_if(speech, &expected, &mut |probabilities| {
            timings.language_detection = milliseconds_since(started);
            if let Some((code, probability)) = most_probable(probabilities, allowed) {
                language = Language { code, probability: Some(probability.into()) };
            }
            language.code == expected
        })?;
        let pieces = match pieces {
            Some(pieces) => pieces,
            None => self.speech_model.decode(speech, &language.code)?,
        };
        self.last_language = Some(language.code.clone());
        Ok((language, pieces))
    }

    /// Mostly the language of the phrase before.
    fn expected_language(&self, allowed: &[String]) -> String {
        let last = self.last_language.iter().filter(|last| allowed.is_empty() || allowed.contains(last));
        last.chain(allowed).next().map_or(COMMON, String::as_str).to_owned()
    }
}

/// The best of the allowed languages, or of all when none is given. The first one wins a tie, also when all are
/// zero.
fn most_probable(probabilities: Vec<(String, f32)>, allowed: &[String]) -> Option<(String, f32)> {
    let probability_of = |code: &String| {
        let found = probabilities.iter().find(|(known, _)| known == code);
        found.map_or(0.0, |(_, probability)| *probability)
    };
    let candidates = if allowed.is_empty() {
        probabilities
    } else {
        allowed.iter().map(|code| (code.clone(), probability_of(code))).collect()
    };
    candidates.into_iter().reduce(|best, other| if other.1 > best.1 { other } else { best })
}

/// The model starts most pieces with a space.
fn join(pieces: &[String]) -> String {
    let texts = pieces.iter().map(|piece| piece.trim());
    texts.filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
}

fn milliseconds_since(moment: Instant) -> f64 {
    moment.elapsed().as_secs_f64() * 1000.0
}
