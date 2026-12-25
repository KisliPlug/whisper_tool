//! Replays recorded recognitions. The models play back what the recorded ones have said.
#![expect(clippy::unwrap_used, reason = "a wrong fixture has to fail the test")]

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tool_core::speech::{LanguageRequest, RecognitionError, Transcript};
use tool_fixtures::{load, replay};
use tool_speech::language::{KNOWN_CODES, LanguageRules};
use tool_speech::recognition::{PhraseRecognizer, SilenceCutter, SpeechModel};
use tool_speech::speech_spans::collect_speech;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// What the speech model has been asked for.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case")]
enum Call {
    DetectLanguage { samples: usize },
    Transcribe { samples: usize, language: Option<String> },
}

struct RecordedSpans(Vec<Range<usize>>);

impl SilenceCutter for RecordedSpans {
    fn cut(&mut self, recording: &[f32]) -> Result<Vec<f32>, RecognitionError> {
        Ok(collect_speech(recording, &self.0))
    }
}

#[derive(Default)]
struct RecordedModel {
    only_language: Option<&'static str>,
    probabilities: Vec<(String, f32)>,
    pieces: Vec<String>,
    calls: Rc<RefCell<Vec<Call>>>,
}

impl SpeechModel for RecordedModel {
    fn only_language(&self) -> Option<&str> {
        self.only_language
    }

    fn language_probabilities(&mut self, speech: &[f32]) -> Result<Vec<(String, f32)>, RecognitionError> {
        self.calls.borrow_mut().push(Call::DetectLanguage { samples: speech.len() });
        Ok(self.probabilities.clone())
    }

    fn decode(&mut self, speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError> {
        let language = Some(language.to_owned());
        self.calls.borrow_mut().push(Call::Transcribe { samples: speech.len(), language });
        Ok(self.pieces.clone())
    }
}

/// Lets the model recognize a recording of this length in which somebody speaks all the time.
fn recognize(model: RecordedModel, samples: usize, languages: &[String]) -> Transcript {
    let everything = RecordedSpans(vec![Range { start: 0, end: samples }]);
    PhraseRecognizer::new(everything, model).transcribe(&vec![0.0; samples], languages).unwrap()
}

fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

/// The rules for the values of `language` and `allowed_languages`.
fn rules(language: &Value, allowed: &Value) -> Result<LanguageRules, String> {
    let code = |setting: &str| LanguageRequest::parse(setting).into_code();
    let allowed: Vec<String> = read::<Vec<String>>(allowed).iter().filter_map(|text| code(text)).collect();
    LanguageRules::new(language.as_str().and_then(code).as_deref(), &allowed)
}

#[test]
fn phrases_become_the_recorded_text() {
    const NOT_LOADED: &str = "a process without its models takes no phrases";
    let changed = [
        (9, "without a list all languages of the model compete before it decodes"),
        (12, NOT_LOADED),
        (13, NOT_LOADED),
    ];
    replay(CRATE, "transcribe_detailed", &changed, |case| {
        let input = &case.input;
        let calls = Rc::default();
        let model = RecordedModel {
            probabilities: read(&input["probabilities"]),
            pieces: read(&input["segments"]),
            calls: Rc::clone(&calls),
            ..RecordedModel::default()
        };
        let spans: Vec<(usize, usize)> = read(&input["spans"]);
        let spans = spans.into_iter().map(|(start, end)| start..end).collect();
        let rules = rules(&input["config_language"], &input["allowed_languages"]).unwrap();
        let request = LanguageRequest::parse(input["language"].as_str().unwrap_or_default());
        let recording = vec![0.0; read(&input["audio_len"])];
        let transcript = PhraseRecognizer::new(RecordedSpans(spans), model)
            .transcribe(&recording, &rules.candidates(&request).unwrap())
            .unwrap();

        let output = &case.output;
        let index = case.index;
        assert_eq!(output["text"], transcript.text, "case {index}");
        assert_eq!(read::<Option<String>>(&output["language"]), transcript.language, "case {index}");
        let probability = transcript.probability.map(|probability| probability as f32);
        assert_eq!(read::<Option<f32>>(&output["language_probability"]), probability, "case {index}");
        assert_eq!(output["speech_seconds"], transcript.speech_seconds, "case {index}");
        assert_eq!(read::<Vec<Call>>(&output["calls"]), *calls.borrow(), "case {index}");
    });
}

#[test]
fn pieces_are_joined_as_recorded() {
    let changed = [(12, "every model names a language")];
    replay(CRATE, "decode_text", &changed, |case| {
        let input = &case.input;
        let detected: Option<String> = read(&input["info_language"]);
        let model = RecordedModel {
            probabilities: detected.into_iter().map(|code| (code, 1.0)).collect(),
            pieces: read(&input["segments"]),
            ..RecordedModel::default()
        };
        let forced: Option<String> = read(&input["language"]);
        let transcript = recognize(model, 16_000, forced.as_slice());
        assert_eq!(case.output["text"], transcript.text, "case {}", case.index);
        assert_eq!(read::<Option<String>>(&case.output["language"]), transcript.language);
    });
}

#[derive(Debug, PartialEq, Deserialize)]
struct Choice {
    language: Option<String>,
    probability: Option<f32>,
    detect_calls: usize,
}

/// Lets a model that gives the languages these probabilities choose one.
fn choose(languages: &[String], probabilities: Vec<(String, f32)>) -> Choice {
    let calls = Rc::default();
    let model = RecordedModel { probabilities, calls: Rc::clone(&calls), ..RecordedModel::default() };
    let transcript = recognize(model, 1, languages);
    let is_detection = |call: &&Call| matches!(call, Call::DetectLanguage { .. });
    let detect_calls = calls.borrow().iter().filter(is_detection).count();
    let probability = transcript.probability.map(|probability| probability as f32);
    Choice { language: transcript.language, probability, detect_calls }
}

/// Why a choice is another one than the recorded one.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// A single allowed language needs no detection.
    NoDetection,
    /// An unknown code is an error at the start.
    Refused,
    /// Without a list the program chooses among all languages. That was left to the model.
    AllCompete,
}

fn change(index: usize) -> Option<Change> {
    match index {
        8 | 20 | 21 | 24 | 25 | 34 | 42 | 49 | 51 | 52 | 55 => Some(Change::NoDetection),
        10 | 11 | 14 => Some(Change::Refused),
        15 | 16 => Some(Change::AllCompete),
        _ => None,
    }
}

#[test]
fn the_most_probable_allowed_language_wins() {
    for case in load(CRATE, "choose_language") {
        let rules = rules(&case.input["effective"], &case.input["allowed_languages"]);
        let recorded: Choice = read(&case.output);
        let expected = match change(case.index) {
            None => recorded,
            Some(Change::NoDetection) => Choice { probability: None, detect_calls: 0, ..recorded },
            Some(Change::AllCompete) => {
                Choice { language: Some("es".to_owned()), probability: Some(0.9), detect_calls: 1 }
            }
            Some(Change::Refused) => {
                assert!(rules.is_err(), "case {}", case.index);
                continue;
            }
        };
        let languages = rules.unwrap().candidates(&LanguageRequest::Configured).unwrap();
        let choice = choose(&languages, read(&case.input["probabilities"]));
        assert_eq!(choice, expected, "case {}", case.index);
    }
}

#[test]
fn an_english_model_is_not_asked_for_the_language() {
    let calls = Rc::default();
    let model =
        RecordedModel { only_language: Some("en"), calls: Rc::clone(&calls), ..RecordedModel::default() };
    let transcript = recognize(model, 16_000, &["ru".to_owned(), "de".to_owned()]);
    assert_eq!((transcript.language.as_deref(), transcript.probability), (Some("en"), None));
    assert_eq!(*calls.borrow(), [Call::Transcribe { samples: 16_000, language: Some("en".to_owned()) }]);
}

#[test]
fn all_languages_of_the_model_are_known() {
    let recorded = load(CRATE, "language_codes").remove(0).output;
    assert_eq!(KNOWN_CODES.as_slice(), read::<Vec<String>>(&recorded));
}
