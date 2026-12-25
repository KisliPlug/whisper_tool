//! Replays recorded recognitions. The models play back what the recorded ones have said.
#![expect(clippy::unwrap_used, reason = "a wrong fixture has to fail the test")]

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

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

/// Somebody speaks all the time.
struct NoSilence;

impl SilenceCutter for NoSilence {
    fn cut(&mut self, recording: &[f32]) -> Result<Vec<f32>, RecognitionError> {
        Ok(recording.to_vec())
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

    fn decode(&mut self, speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError> {
        let language = Some(language.to_owned());
        self.calls.borrow_mut().push(Call::Transcribe { samples: speech.len(), language });
        Ok(self.pieces.clone())
    }

    fn decode_if(
        &mut self,
        speech: &[f32],
        language: &str,
        goes_on: &mut dyn FnMut(Vec<(String, f32)>) -> bool,
    ) -> Result<Option<Vec<String>>, RecognitionError> {
        self.calls.borrow_mut().push(Call::DetectLanguage { samples: speech.len() });
        goes_on(self.probabilities.clone()).then(|| self.decode(speech, language)).transpose()
    }
}

/// Lets the model recognize a recording of this length.
fn recognize(model: RecordedModel, samples: usize, languages: &[String]) -> Transcript {
    PhraseRecognizer::new(NoSilence, model).transcribe(&vec![0.0; samples], languages).unwrap()
}

fn codes(languages: &[&str]) -> Vec<String> {
    languages.iter().map(ToString::to_string).collect()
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
    let transcript = recognize(model, 16_000, &codes(&["ru", "de"]));
    assert_eq!((transcript.language.as_deref(), transcript.probability), (Some("en"), None));
    assert_eq!(*calls.borrow(), [Call::Transcribe { samples: 16_000, language: Some("en".to_owned()) }]);
}

#[test]
fn all_languages_of_the_model_are_known() {
    let recorded = load(CRATE, "language_codes").remove(0).output;
    assert_eq!(KNOWN_CODES.as_slice(), read::<Vec<String>>(&recorded));
}

/// The first sample of a phrase is the position of its language in this list. Behind it there is nothing to hear.
const SPOKEN: [&str; 3] = ["ru", "en", "de"];

/// Writes the name of the language that it has been told.
struct Polyglot {
    calls: Rc<RefCell<Vec<String>>>,
}

impl SpeechModel for Polyglot {
    fn only_language(&self) -> Option<&str> {
        None
    }

    fn decode(&mut self, _speech: &[f32], language: &str) -> Result<Vec<String>, RecognitionError> {
        self.calls.borrow_mut().push(language.to_owned());
        Ok(vec![language.to_owned()])
    }

    fn decode_if(
        &mut self,
        speech: &[f32],
        language: &str,
        goes_on: &mut dyn FnMut(Vec<(String, f32)>) -> bool,
    ) -> Result<Option<Vec<String>>, RecognitionError> {
        let Some(spoken) = SPOKEN.get(speech[0] as usize) else { return Ok(Some(Vec::new())) };
        let probability = |code: &str| if code == *spoken { 0.8 } else { 0.1 };
        if goes_on(SPOKEN.map(|code| (code.to_owned(), probability(code))).into()) {
            return self.decode(speech, language).map(Some);
        }
        self.calls.borrow_mut().push(format!("not {language}"));
        Ok(None)
    }
}

struct Conversation {
    recognizer: PhraseRecognizer<NoSilence, Polyglot>,
    calls: Rc<RefCell<Vec<String>>>,
}

impl Conversation {
    fn new() -> Self {
        let calls = Rc::default();
        let model = Polyglot { calls: Rc::clone(&calls) };
        Self { recognizer: PhraseRecognizer::new(NoSilence, model), calls }
    }

    fn hear(&mut self, sample: f32, allowed: &[&str]) -> Transcript {
        self.recognizer.transcribe(&[sample], &codes(allowed)).unwrap()
    }

    /// What the model has to do for a phrase. The text must be in the language of the phrase.
    fn say(&mut self, language: &str, allowed: &[&str]) -> Vec<String> {
        let position = SPOKEN.iter().position(|spoken| *spoken == language).unwrap();
        let transcript = self.hear(position as f32, allowed);
        assert_eq!((transcript.text.as_str(), transcript.language.as_deref()), (language, Some(language)));
        self.calls.take()
    }
}

#[test]
fn the_model_begins_again_only_when_the_language_changes() {
    for allowed in [["en", "ru"].as_slice(), &[]] {
        let mut conversation = Conversation::new();
        assert_eq!(conversation.say("en", allowed), ["en"]);
        assert_eq!(conversation.say("ru", allowed), ["not en", "ru"]);
        assert_eq!(conversation.say("ru", allowed), ["ru"]);
        assert_eq!(conversation.say("en", allowed), ["not ru", "en"]);
    }
}

#[test]
fn the_language_before_is_only_expected_when_it_is_allowed() {
    let mut conversation = Conversation::new();
    assert_eq!(conversation.say("ru", &["ru", "en"]), ["ru"]);
    assert_eq!(conversation.say("de", &["en", "de"]), ["not en", "de"]);
}

#[test]
fn a_phrase_without_a_choice_is_no_hint_for_the_next_one() {
    let mut conversation = Conversation::new();
    assert_eq!(conversation.say("ru", &["ru", "en"]), ["ru"]);
    assert_eq!(conversation.say("en", &["en"]), ["en"]);
    assert_eq!(conversation.say("ru", &["ru", "en"]), ["ru"]);
}

#[test]
fn a_sound_too_short_to_hear_has_no_text() {
    let transcript = Conversation::new().hear(SPOKEN.len() as f32, &["ru", "en"]);
    assert_eq!((transcript.text.as_str(), transcript.probability), ("", None));
}

/// Takes this long to hear and to write.
struct SlowModel {
    hearing: Duration,
    writing: Duration,
}

impl SpeechModel for SlowModel {
    fn only_language(&self) -> Option<&str> {
        None
    }

    fn decode(&mut self, _speech: &[f32], _language: &str) -> Result<Vec<String>, RecognitionError> {
        thread::sleep(self.hearing + self.writing);
        Ok(Vec::new())
    }

    fn decode_if(
        &mut self,
        _speech: &[f32],
        language: &str,
        goes_on: &mut dyn FnMut(Vec<(String, f32)>) -> bool,
    ) -> Result<Option<Vec<String>>, RecognitionError> {
        thread::sleep(self.hearing);
        assert!(goes_on(vec![(language.to_owned(), 1.0)]));
        thread::sleep(self.writing);
        Ok(Some(Vec::new()))
    }
}

#[test]
fn no_moment_is_counted_twice() {
    let model = SlowModel { hearing: Duration::from_millis(40), writing: Duration::from_millis(20) };
    let mut recognizer = PhraseRecognizer::new(NoSilence, model);
    let mut measure = |languages: &[&str]| {
        let started = Instant::now();
        let timings = recognizer.transcribe(&[0.0], &codes(languages)).unwrap().timings;
        let sum = timings.silence_cutting + timings.language_detection + timings.decoding;
        assert!(sum <= started.elapsed().as_secs_f64() * 1000.0, "{timings:?}");
        timings
    };
    let with_choice = measure(&["en", "ru"]);
    assert!(with_choice.language_detection > 35.0 && with_choice.decoding > 15.0, "{with_choice:?}");
    let without_choice = measure(&["en"]);
    assert!(without_choice.language_detection == 0.0 && without_choice.decoding > 55.0, "{without_choice:?}");
}
