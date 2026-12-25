//! The speech model: tells languages apart and turns speech into text.

use std::ffi::c_int;
use std::mem;

use tool_core::speech::{RecognitionError, SAMPLE_RATE};
use tool_speech::recognition::SpeechModel;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperError, WhisperState,
    get_lang_id,
};

use super::hardware::Hardware;
use super::language::{Decision, Progress, Question};
use super::window::with_quiet_tail;

/// The language of models that know only one.
const ENGLISH: &str = "en";

/// How many texts are compared when the most probable one looks wrong and randomness has to help.
const BEST_OF: c_int = 5;

/// whisper.cpp reports this when it has no memory for more texts at once. It has freed the state then.
const STATE_FREED: c_int = -7;

pub(crate) struct Decoder {
    context: WhisperContext,
    /// Missing after whisper.cpp has freed it. The next phrase gets a new one.
    state: Option<WhisperState>,
    beam_size: c_int,
    threads: u16,
}

impl Decoder {
    pub(super) fn load(path: &str, beam_size: c_int, hardware: &Hardware) -> Result<Self, WhisperError> {
        let mut parameters = WhisperContextParameters::default();
        parameters.use_gpu(hardware.card.is_some());
        parameters.gpu_device(hardware.card.unwrap_or_default());
        // The text stays the same. A graphics card needs half the time with it, the processor needs longer.
        parameters.flash_attn(hardware.card.is_some());
        let context = WhisperContext::new_with_params(path, parameters)?;
        let state = Some(context.create_state()?);
        Ok(Self { context, state, beam_size, threads: hardware.threads })
    }

    /// Does everything once that a phrase can need, so that the first phrase does not wait for it.
    pub(super) fn warm_up(&mut self, recording: &[f32]) -> Result<(), RecognitionError> {
        // The memory grows with the number of texts at once. A phrase must never have to ask for more.
        let mut parameters = parameters(self.beam_size.max(BEST_OF), self.threads, ENGLISH);
        parameters.set_max_tokens(4);
        parameters.set_temperature_inc(0.0);
        self.run_if(parameters, recording, &mut |_| true).map(drop)
    }

    /// Returns the segments, or nothing when the decision was to stop.
    fn run_if(
        &mut self,
        mut parameters: FullParams,
        speech: &[f32],
        decision: &mut Decision,
    ) -> Result<Option<Vec<String>>, RecognitionError> {
        let mut question = Question::new(self.threads.into(), decision);
        // SAFETY: the question is only used again after `run` has used up the parameters.
        unsafe { question.ask_during(&mut parameters) };
        let segments = self.run(parameters, speech);
        match question.progress() {
            Progress::Stopped => Ok(None),
            Progress::Failed => Err(RecognitionError("the language could not be detected".to_owned())),
            _ => segments.map(Some),
        }
    }

    /// Returns the segments.
    fn run(&mut self, mut parameters: FullParams, speech: &[f32]) -> Result<Vec<String>, RecognitionError> {
        parameters.set_duration_ms(milliseconds(speech));
        let segments = self.state().and_then(|state| {
            state.full(parameters, &with_quiet_tail(speech))?;
            state.as_iter().map(|segment| Ok(segment.to_str_lossy()?.into_owned())).collect()
        });
        if matches!(segments, Err(WhisperError::GenericError(STATE_FREED))) {
            // Dropping it would free the same memory again.
            mem::forget(self.state.take());
        }
        segments.map_err(|error| RecognitionError(format!("the speech could not be decoded: {error}")))
    }

    fn state(&mut self) -> Result<&mut WhisperState, WhisperError> {
        let state = match self.state.take() {
            Some(state) => state,
            None => self.context.create_state()?,
        };
        Ok(self.state.insert(state))
    }

    fn parameters_for<'a>(&self, language: &'a str) -> Result<FullParams<'a, 'static>, RecognitionError> {
        if get_lang_id(language).is_none() {
            return Err(RecognitionError(format!("the model does not know the language {language}")));
        }
        Ok(parameters(self.beam_size, self.threads, language))
    }
}

impl SpeechModel for Decoder {
    fn only_language(&self) -> Option<&str> {
        (!self.context.is_multilingual()).then_some(ENGLISH)
    }

    fn decode(&mut self, speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError> {
        self.run(self.parameters_for(language)?, speech)
    }

    fn decode_if(
        &mut self,
        speech: &[f32],
        language: &str,
        goes_on: &mut dyn FnMut(Vec<(String, f32)>) -> bool,
    ) -> Result<Option<Vec<String>>, RecognitionError> {
        self.run_if(self.parameters_for(language)?, speech, goes_on)
    }
}

fn parameters(beam_size: c_int, threads: u16, language: &str) -> FullParams<'_, 'static> {
    let mut parameters = FullParams::new(strategy(beam_size));
    parameters.set_n_threads(threads.into());
    parameters.set_language(Some(language));
    parameters.set_translate(false);
    // Earlier text as a hint makes the model repeat it.
    parameters.set_no_context(true);
    parameters.set_n_max_text_ctx(0);
    // A text that repeats itself or is improbable gets further attempts with more randomness.
    parameters.set_temperature(0.0);
    parameters.set_temperature_inc(0.2);
    parameters.set_entropy_thold(2.4);
    parameters.set_logprob_thold(-1.0);
    parameters.set_no_speech_thold(0.6);
    // Keeps out empty beginnings and descriptions of sounds, such as "(music)".
    parameters.set_suppress_blank(true);
    parameters.set_suppress_nst(true);
    // The times are not used, but the model needs them to go through recordings of more than 30 s.
    parameters.set_no_timestamps(false);
    parameters.set_max_initial_ts(1.0);
    // 0 is the full length. A shorter one is faster and ruins the text.
    parameters.set_audio_ctx(0);
    // The output belongs to the protocol.
    parameters.set_print_special(false);
    parameters.set_print_progress(false);
    parameters.set_print_realtime(false);
    parameters.set_print_timestamps(false);
    parameters
}

/// Never zero, because whisper.cpp would look for text in the whole tail then.
fn milliseconds(speech: &[f32]) -> c_int {
    let samples_per_millisecond = SAMPLE_RATE as usize / 1000;
    c_int::try_from(speech.len().div_ceil(samples_per_millisecond)).unwrap_or(c_int::MAX)
}

fn strategy(beam_size: c_int) -> SamplingStrategy {
    if beam_size == 1 {
        SamplingStrategy::Greedy { best_of: BEST_OF }
    } else {
        SamplingStrategy::BeamSearch { beam_size, patience: -1.0 }
    }
}

#[cfg(test)]
mod tests {
    use std::env;

    use tool_speech::language::KNOWN_CODES;
    use whisper_rs::{get_lang_max_id, get_lang_str};

    use super::super::messages;
    use super::super::tests::recording;
    use super::*;

    #[test]
    fn a_beam_of_one_is_a_greedy_search() {
        assert!(matches!(strategy(1), SamplingStrategy::Greedy { best_of: 5 }));
        assert!(matches!(strategy(4), SamplingStrategy::BeamSearch { beam_size: 4, .. }));
    }

    #[test]
    fn a_length_in_milliseconds_is_rounded_up() {
        for (samples, expected) in [(1, 1), (16, 1), (17, 2), (16_000, 1000)] {
            assert_eq!(milliseconds(&vec![0.0; samples]), expected);
        }
    }

    #[test]
    fn the_library_has_the_languages_that_the_settings_accept() {
        let mut languages: Vec<&str> = (0..=get_lang_max_id()).filter_map(get_lang_str).collect();
        languages.sort_unstable();
        let mut accepted = KNOWN_CODES;
        accepted.sort_unstable();
        assert_eq!(languages, accepted);
    }

    /// `ENGINE_TEST_MODEL` is the file of a speech model.
    #[test]
    #[ignore = "needs a model file"]
    fn a_model_that_stops_writes_nothing_and_reports_no_error() {
        messages::show_problems_only();
        let hardware = Hardware::choose(1).unwrap();
        let mut decoder = Decoder::load(&env::var("ENGINE_TEST_MODEL").unwrap(), 1, &hardware).unwrap();
        let speech = recording("en_fleurs_04s.wav");
        assert_eq!(decoder.decode_if(&speech, ENGLISH, &mut |_| false), Ok(None));
        assert_eq!(decoder.state().unwrap().full_n_segments(), 0);
        assert_eq!(messages::with_reason("no text".to_owned()), "no text");
        let text = decoder.decode_if(&speech, ENGLISH, &mut |_| true).unwrap().unwrap().concat();
        assert!(text.contains("half an hour"), "{text}");
    }
}
