//! Starts the finished program and talks to it like the application does.
//!
//! The tests with a model take their files from environment variables. `ENGINE_TEST_MODEL` and
//! `ENGINE_TEST_SILENCE_MODEL` are model files. `ENGINE_TEST_CLIPS` is a folder with recordings, 16 kHz and one
//! channel. For each `name.txt` with the spoken words there is a `name.wav`. The text is empty for noise. More than
//! 30 s of the recordings are in Russian.

#![expect(clippy::unwrap_used, reason = "a test ends at the first surprise")]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};

use tool_core::speech::{RecognitionError, SAMPLE_RATE, Transcript};
use tool_speech::protocol::{
    Answer, Arguments, FailureKind, Request, Startup, read_message, write_message, write_samples,
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_whisper-engine");

/// Expects that the program gives up, and that it says so with a single message.
fn failed_start(arguments: &[OsString]) -> (FailureKind, String) {
    let result = Command::new(PROGRAM).args(arguments).output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    let mut output = result.stdout.as_slice();
    let startup = read_message::<Startup>(&mut output).unwrap().unwrap();
    assert!(output.is_empty(), "{output:?}");
    match startup {
        Startup::Failed { kind, message } => (kind, message),
        Startup::Ready { .. } => panic!("the program has started"),
    }
}

#[test]
fn a_wrong_command_line_is_reported() {
    let failure = failed_start(&["--model".into()]);
    assert_eq!(failure, (FailureKind::Input, "--model needs a value".to_owned()));
}

#[test]
fn a_missing_model_file_is_named() {
    let model = PathBuf::from("no such folder/model.bin");
    let arguments = Arguments { model, silence_model: "silence.bin".into(), beam_size: 1 };
    let (kind, message) = failed_start(&arguments.to_command_line());
    assert_eq!(kind, FailureKind::Input);
    assert!(message.starts_with("no such folder/model.bin: "), "{message}");
}

/// Expects that the program does not take a file with this content for any of its two models.
fn expect_refusal(name: &str, content: &str, (kind, reason): (FailureKind, &str)) {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&file, content).unwrap();
    let arguments = Arguments { model: file.clone(), silence_model: file.clone(), beam_size: 1 };
    let failure = failed_start(&arguments.to_command_line());
    assert_eq!(failure, (kind, format!("{}: {reason}", file.display())));
}

#[test]
fn an_empty_file_is_no_model() {
    expect_refusal("empty.bin", "", (FailureKind::Input, "this is not a model of whisper.cpp"));
}

#[test]
fn another_model_is_not_the_silence_model() {
    let reason = "this is not the silence model, or it is damaged";
    expect_refusal("beginning.bin", "lmgg", (FailureKind::SilenceModel, reason));
}

struct Engine {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Engine {
    fn start(beam_size: u32) -> Self {
        let file = |variable| PathBuf::from(env::var_os(variable).expect(variable));
        let (model, silence_model) = (file("ENGINE_TEST_MODEL"), file("ENGINE_TEST_SILENCE_MODEL"));
        let mut process = Command::new(PROGRAM)
            .args(Arguments { model, silence_model, beam_size }.to_command_line())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let startup = read_message::<Startup>(&mut output).unwrap().unwrap();
        assert!(matches!(startup, Startup::Ready { .. }), "{startup:?}");
        Self { process, input, output }
    }

    fn transcribe(&mut self, samples: &[f32], languages: &[&str]) -> Result<Transcript, RecognitionError> {
        let languages = languages.iter().map(ToString::to_string).collect();
        write_message(&mut self.input, &Request { samples: samples.len(), languages }).unwrap();
        write_samples(&mut self.input, samples).unwrap();
        read_message::<Answer>(&mut self.output).unwrap().unwrap().into_result()
    }

    /// Ends the input and expects no further message.
    fn end(self) -> ExitStatus {
        let Self { mut process, input, mut output } = self;
        drop(input);
        let mut rest = Vec::new();
        output.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "{rest:?}");
        process.wait().unwrap()
    }
}

struct Clip {
    name: String,
    samples: Vec<f32>,
    words: Vec<String>,
}

fn clips() -> Vec<Clip> {
    let folder = env::var_os("ENGINE_TEST_CLIPS").expect("ENGINE_TEST_CLIPS");
    let paths = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    paths
        .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .map(|path| clip(&path))
        .collect()
}

fn clip(text: &Path) -> Clip {
    let name = text.file_stem().unwrap().display().to_string();
    let words = words(&fs::read_to_string(text).unwrap());
    let mut file = hound::WavReader::open(text.with_extension("wav")).unwrap();
    assert_eq!((file.spec().sample_rate, file.spec().channels), (SAMPLE_RATE, 1), "{name}");
    let samples = file.samples::<i16>().map(|sample| f32::from(sample.unwrap()) / 32_768.0).collect();
    Clip { name, samples, words }
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn check(clip: &Clip, transcript: &Transcript) {
    let heard = words(&transcript.text);
    let known = clip.words.iter().filter(|word| heard.contains(word)).count();
    let name = &clip.name;
    println!("{name}: {known} of {} words, {transcript:?}", clip.words.len());
    if clip.words.is_empty() {
        assert_eq!(transcript.text, "", "{name}");
        assert_eq!(transcript.language, None, "{name}");
    } else {
        // Small models and unusual spellings are welcome, another text is not.
        assert!(known * 2 > clip.words.len(), "{name}: {}", transcript.text);
        assert!(transcript.probability.is_some_and(|probability| probability > 0.5), "{name}");
        // Short phrases have come back in quotation marks.
        assert!(transcript.text.starts_with(char::is_alphanumeric), "{name}: {}", transcript.text);
    }
}

#[test]
#[ignore = "needs a model file"]
fn recordings_become_text() {
    let clips = clips();
    assert!(!clips.is_empty());
    for beam_size in [1, 5] {
        let mut engine = Engine::start(beam_size);
        for clip in &clips {
            check(clip, &engine.transcribe(&clip.samples, &["ru", "en"]).unwrap());
        }
        assert_eq!(engine.end().code(), Some(0));
    }
}

/// Each time the engine expects the language of the phrase before.
#[test]
#[ignore = "needs a model file"]
fn the_language_can_change_with_every_phrase() {
    let mut clips = clips();
    clips.retain(|clip| !clip.words.is_empty());
    let (english, russian): (Vec<Clip>, Vec<Clip>) =
        clips.into_iter().partition(|clip| clip.words.iter().all(|word| word.is_ascii()));
    assert!(!english.is_empty() && !russian.is_empty());

    let mut engine = Engine::start(1);
    for (english, russian) in english.iter().zip(&russian) {
        for (clip, language) in [(english, "en"), (russian, "ru")] {
            let transcript = engine.transcribe(&clip.samples, &["ru", "en"]).unwrap();
            check(clip, &transcript);
            assert_eq!(transcript.language.as_deref(), Some(language), "{}", clip.name);
        }
    }
    assert_eq!(engine.end().code(), Some(0));
}

/// A model that has to listen on behind the speech adds "to be continued" or repeats the last sentence.
#[test]
#[ignore = "needs a model file"]
fn a_long_dictation_ends_with_its_last_word() {
    let mut russian = clips();
    russian.retain(|clip| clip.words.iter().any(|word| !word.is_ascii()));
    russian.sort_by_key(|clip| clip.samples.len());
    let samples: Vec<f32> = russian.iter().flat_map(|clip| clip.samples.iter().copied()).collect();
    assert!(samples.len() > 30 * SAMPLE_RATE as usize, "the recordings in Russian are too short");

    let mut engine = Engine::start(1);
    // The engine expects the first language, so it does not begin again.
    let transcript = engine.transcribe(&samples, &["ru", "en"]).unwrap();
    let last_word = russian.last().unwrap().words.last();
    assert_eq!(words(&transcript.text).last(), last_word, "{transcript:?}");
    assert_eq!(transcript.language.as_deref(), Some("ru"));
    assert_eq!(engine.end().code(), Some(0));
}

#[test]
#[ignore = "needs a model file"]
fn languages_are_forced_detected_or_refused() {
    let clip = clips().into_iter().find(|clip| !clip.words.is_empty()).unwrap();
    let mut engine = Engine::start(1);

    let refused = engine.transcribe(&clip.samples, &["xx"]).unwrap_err();
    assert!(refused.0.contains("xx"), "{refused}");

    let forced = engine.transcribe(&clip.samples, &["en"]).unwrap();
    assert_eq!((forced.language.as_deref(), forced.probability), (Some("en"), None));

    let allowed = engine.transcribe(&clip.samples, &["ru", "en"]).unwrap();
    let detected = engine.transcribe(&clip.samples, &[]).unwrap();
    assert_eq!(detected, Transcript { timings: detected.timings, ..allowed });

    let nothing = engine.transcribe(&[], &["en"]).unwrap();
    assert_eq!(nothing, Transcript { timings: nothing.timings, ..Transcript::default() });
    assert_eq!(engine.end().code(), Some(0));
}
