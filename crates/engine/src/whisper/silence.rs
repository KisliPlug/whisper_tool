//! The model that tells speech from silence.

use std::ffi::c_int;

use tool_core::speech::RecognitionError;
use tool_speech::recognition;
use tool_speech::speech_spans::{SpanRules, WINDOW, amplified, collect_speech, speech_spans, window_count};
use whisper_rs::{WhisperError, WhisperVadContext, WhisperVadContextParams};

/// A window is so little work that several threads mostly wait for each other. On a busy computer that
/// takes seconds instead of milliseconds.
const THREADS: c_int = 1;

pub(crate) struct SilenceCutter {
    model: WhisperVadContext,
}

impl SilenceCutter {
    pub(super) fn load(path: &str) -> Result<Self, WhisperError> {
        let mut parameters = WhisperVadContextParams::new();
        parameters.set_n_threads(THREADS);
        parameters.set_use_gpu(false);
        Ok(Self { model: WhisperVadContext::new(path, parameters)? })
    }

    /// How sure the model is that somebody speaks, for each window of the recording.
    fn probabilities(&mut self, mut recording: Vec<f32>) -> Result<&[f32], WhisperError> {
        recording.resize(window_count(recording.len()) * WINDOW, 0.0);
        self.model.detect_speech(&recording)?;
        Ok(self.model.probabilities())
    }
}

impl recognition::SilenceCutter for SilenceCutter {
    fn cut(&mut self, recording: &[f32]) -> Result<Vec<f32>, RecognitionError> {
        let probabilities = self
            .probabilities(amplified(recording))
            .map_err(|error| RecognitionError(format!("the silence could not be removed: {error}")))?;
        let spans = speech_spans(probabilities, recording.len(), &SpanRules::default());
        Ok(collect_speech(recording, &spans))
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::path::Path;

    use super::*;

    fn recording(path: &Path) -> Vec<f32> {
        let mut file = hound::WavReader::open(path).unwrap();
        file.samples::<i16>().map(|sample| f32::from(sample.unwrap()) / 32_768.0).collect()
    }

    /// `ENGINE_TEST_SILENCE_MODEL` is the file `ggml-silero-v6.2.0.bin`, `ENGINE_TEST_CLIPS` the folder with
    /// the recordings.
    #[test]
    #[ignore = "needs a model file"]
    fn the_model_gives_the_recorded_probabilities() {
        const TOLERANCE: f64 = 0.02;
        // The spans are older than the default rules.
        let rules = SpanRules {
            starts_from: 0.5,
            silence_below: 0.35,
            shortest_last_phrase: 0,
            ..SpanRules::default()
        };
        let mut cutter = SilenceCutter::load(&env::var("ENGINE_TEST_SILENCE_MODEL").unwrap()).unwrap();
        let clips = env::var_os("ENGINE_TEST_CLIPS").unwrap();
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "whispercpp_vad_reference") {
            let name = Path::new(case.input["wav"].as_str().unwrap()).file_name().unwrap();
            let recording = recording(&Path::new(&clips).join(name));

            let expected = case.output["probabilities"].as_array().unwrap();
            let actual = cutter.probabilities(recording.clone()).unwrap();
            assert_eq!(actual.len(), expected.len(), "{name:?}");
            for (window, (actual, expected)) in actual.iter().zip(expected).enumerate() {
                let difference = f64::from(*actual) - expected.as_f64().unwrap();
                assert!(difference.abs() < TOLERANCE, "{name:?}, window {window}: {actual} {expected}");
            }

            let spans = speech_spans(actual, recording.len(), &rules);
            let spans: Vec<_> = spans.iter().map(|span| [span.start as u64, span.end as u64]).collect();
            let recorded = case.output["spans"].as_array().unwrap();
            let recorded: Vec<_> =
                recorded.iter().map(|span| [0, 1].map(|end| span[end].as_u64().unwrap())).collect();
            assert_eq!(spans, recorded, "{name:?}");
        }
    }
}
