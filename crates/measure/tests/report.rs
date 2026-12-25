//! Scores and their summary.

#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::path::{Path, PathBuf};

use hound::{SampleFormat, WavSpec, WavWriter};
use tool_measure::corpus::{Category, Clip};
use tool_measure::recognizer::{Facts, Recognizer};
use tool_measure::report::{Row, Share, Summary, measure};
use tool_measure::score::{Score, missing_terms};
use tool_measure::wave;

fn clip(category: Category, reference: &str) -> Clip {
    Clip {
        id: reference.to_owned(),
        audio: PathBuf::new(),
        category,
        reference: reference.to_owned(),
        expected_target: None,
        terms: vec![],
    }
}

fn command(reference: &str, target: Option<&str>) -> Clip {
    Clip { expected_target: target.map(str::to_owned), ..clip(Category::Command, reference) }
}

fn row(clip: &Clip, text: &str, milliseconds: f64) -> Row {
    Row {
        id: clip.id.clone(),
        category: clip.category,
        reference: clip.reference.clone(),
        text: text.to_owned(),
        score: Score::of(text, clip),
        terms: clip.terms.len(),
        missing_terms: missing_terms(text, clip),
        audio_seconds: 2.0,
        milliseconds,
    }
}

#[test]
fn every_kind_of_recording_is_counted_on_its_own() {
    let terms =
        Clip { terms: vec!["CUDA runtime".to_owned()], ..clip(Category::Terms, "Check CUDA runtime") };
    let summary = Summary::of(&[
        row(&clip(Category::Ru, "Труба, 42 мм."), "труба 24 мм", 2.0),
        row(&clip(Category::En, "Two words"), "two words", 3.0),
        row(&terms, "Check CUDA 12 runtime", 4.0),
        row(&command("Task kill Revit", Some("revit")), "Task, kill Revit.", 5.0),
        row(&command("Task kill Revit", Some("revit")), "Task kill Chrome", 5.0),
        row(&command("Task kill Revit", Some("revit")), "Open Revit", 5.0),
        row(&command("Task build Revit", None), "Task kill Revit", 5.0),
        row(&command("Open Revit", None), "Open Revit", 5.0),
        row(&clip(Category::Silence, ""), "", 9.0),
        row(&clip(Category::Noise, ""), "Спасибо.", 1.0),
    ]);
    let share = |count, of| Share { count, of };
    assert_eq!(summary.word_errors[&Category::Ru], share(1, 3));
    assert_eq!(summary.word_errors[&Category::En], share(0, 2));
    assert_eq!(summary.missing_terms, share(1, 1));
    assert_eq!(summary.understood_commands, share(1, 3));
    assert_eq!(summary.wrong_programs, 1);
    assert_eq!(summary.false_commands, share(1, 2));
    assert_eq!(summary.silence_with_text, share(0, 1));
    assert_eq!(summary.noise_with_text, share(1, 1));
    assert_eq!((summary.clips, summary.audio_seconds), (10, 20.0));
    assert_eq!((summary.median_ms, summary.p95_ms), (5.0, 9.0));
}

#[test]
fn one_slow_recording_of_twenty_does_not_count_for_the_95_percent() {
    let clip = clip(Category::En, "Text");
    let rows: Vec<Row> = (1..=20).map(|time| row(&clip, "Text", f64::from(time))).collect();
    assert_eq!(Summary::of(&rows).p95_ms, 19.0);
    assert_eq!(Summary::of(&rows[..1]).p95_ms, 1.0);
    assert_eq!(Summary::of(&[]), Summary::default());
}

#[test]
fn terms_have_to_be_whole_words() {
    let clip =
        Clip { terms: vec!["flange".to_owned(), "CTranslate2".to_owned()], ..clip(Category::Terms, "-") };
    assert_eq!(missing_terms("The FLANGE, ctranslate2.", &clip), Vec::<String>::new());
    assert_eq!(missing_terms("Two flanges and C Translate 2", &clip), clip.terms);
}

/// Numbers its answers.
struct Counter(usize);

impl Recognizer for Counter {
    fn transcribe(&mut self, _: &Clip) -> Result<String, String> {
        self.0 += 1;
        Ok(self.0.to_string())
    }

    fn facts(&self) -> Facts {
        Facts::default()
    }
}

#[test]
fn the_first_three_answers_do_not_count() {
    let folder = tempfile::tempdir().unwrap();
    let audio = folder.path().join("clip.wav");
    write(&audio, 1, 16_000, &[0; 8_000]);
    let clip = Clip { audio, ..clip(Category::En, "4") };
    let rows = measure(&[clip.clone(), clip], &mut Counter(0)).unwrap();
    let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, ["4", "5"]);
    assert_eq!(rows[0].audio_seconds, 0.5);
}

#[test]
fn recordings_become_one_channel_for_the_recognition() {
    let folder = tempfile::tempdir().unwrap();
    let audio = folder.path().join("clip.wav");
    write(&audio, 2, 48_000, &[8_192, 24_576].repeat(4_800));
    let samples = wave::read(&audio).unwrap();
    assert_eq!(samples.len(), 1_600);
    assert!(samples.iter().all(|sample| (sample - 0.5).abs() < 1e-6));
    assert_eq!(wave::seconds(&audio), Ok(0.1));
    assert!(wave::read(folder.path()).is_err());
}

fn write(path: &Path, channels: u16, sample_rate: u32, samples: &[i16]) {
    let format = WavSpec { channels, sample_rate, bits_per_sample: 16, sample_format: SampleFormat::Int };
    let mut file = WavWriter::create(path, format).unwrap();
    for sample in samples {
        file.write_sample(*sample).unwrap();
    }
    file.finalize().unwrap();
}
