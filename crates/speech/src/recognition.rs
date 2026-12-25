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

    /// How probable each language is that the model knows.
    fn language_probabilities(&mut self, speech: &[f32]) -> Result<Vec<(String, f32)>, RecognitionError>;

    /// The text in pieces, as the model divides it.
    fn decode(&mut self, speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError>;
}

pub struct PhraseRecognizer<C, M> {
    silence_cutter: C,
    speech_model: M,
}

struct Language {
    code: String,
    /// Known when there was a choice.
    probability: Option<f64>,
}

impl<C: SilenceCutter, M: SpeechModel> PhraseRecognizer<C, M> {
    pub fn new(silence_cutter: C, speech_model: M) -> Self {
        Self { silence_cutter, speech_model }
    }

    /// Of several languages the most probable one is used, and without any the most probable of all.
    pub fn transcribe(
        &mut self,
        recording: &[f32],
        languages: &[String],
    ) -> Result<Transcript, RecognitionError> {
        let mut timings = Timings::default();
        let speech = timed(&mut timings.silence_cutting, || self.silence_cutter.cut(recording))?;
        if speech.is_empty() {
            return Ok(Transcript { timings, ..Transcript::default() });
        }
        let Language { code, probability } =
            timed(&mut timings.language_detection, || self.choose_language(&speech, languages))?;
        let pieces = timed(&mut timings.decoding, || self.speech_model.decode(&speech, &code))?;
        Ok(Transcript {
            text: join(&pieces),
            language: Some(code),
            probability,
            speech_seconds: speech.len() as f64 / f64::from(SAMPLE_RATE),
            timings,
        })
    }

    fn choose_language(&mut self, speech: &[f32], allowed: &[String]) -> Result<Language, RecognitionError> {
        let certain = |code: &str| Ok(Language { code: code.to_owned(), probability: None });
        if let Some(only) = self.speech_model.only_language() {
            return certain(only);
        }
        if let [only] = allowed {
            return certain(only);
        }
        let probabilities = self.speech_model.language_probabilities(speech)?;
        let (code, probability) = most_probable(probabilities, allowed)
            .ok_or_else(|| RecognitionError("the model does not know any language".to_owned()))?;
        Ok(Language { code, probability: Some(probability.into()) })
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

/// Runs the step and stores how many milliseconds it took.
fn timed<T>(milliseconds: &mut f64, step: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = step();
    *milliseconds = started.elapsed().as_secs_f64() * 1000.0;
    result
}
