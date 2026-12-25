//! The conversation with the application. It knows nothing about whisper.cpp.

use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::time::Duration;

use tool_core::speech::{RecognitionError, Transcript};
use tool_speech::protocol::{
    Answer, Arguments, FailureKind, Request, Startup, read_message, read_samples, write_message,
};
use tool_speech::recognition::{PhraseRecognizer, SilenceCutter, SpeechModel};

pub(crate) trait Recognizer {
    /// The languages mean the same as in [`Request`].
    fn transcribe(&mut self, samples: &[f32], languages: &[String]) -> Result<Transcript, RecognitionError>;
}

impl<C: SilenceCutter, M: SpeechModel> Recognizer for PhraseRecognizer<C, M> {
    fn transcribe(&mut self, samples: &[f32], languages: &[String]) -> Result<Transcript, RecognitionError> {
        PhraseRecognizer::transcribe(self, samples, languages)
    }
}

/// A recognizer that answers its first phrase as fast as the others.
pub(crate) struct Loaded<R> {
    pub(crate) recognizer: R,
    pub(crate) load: Duration,
    pub(crate) warm_up: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LoadError {
    pub(crate) kind: FailureKind,
    pub(crate) message: String,
}

impl LoadError {
    pub(crate) fn input(message: String) -> Self {
        Self { kind: FailureKind::Input, message }
    }

    pub(crate) fn device(message: String) -> Self {
        Self { kind: FailureKind::Device, message }
    }
}

/// Loads the recognizer, tells how that went and answers requests until the input ends.
pub(crate) fn run<R: Recognizer>(
    arguments: impl IntoIterator<Item = OsString>,
    load: impl FnOnce(&Arguments) -> Result<Loaded<R>, LoadError>,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    let arguments = Arguments::parse(arguments).map_err(LoadError::input);
    match arguments.and_then(|arguments| load(&arguments)) {
        Ok(Loaded { mut recognizer, load, warm_up }) => {
            let ready =
                Startup::Ready { load_seconds: load.as_secs_f64(), warm_up_seconds: warm_up.as_secs_f64() };
            write_message(&mut output, &ready)?;
            answer_requests(&mut recognizer, &mut input, &mut output)
        }
        Err(LoadError { kind, message }) => {
            write_message(&mut output, &Startup::Failed { kind, message: message.clone() })?;
            Err(io::Error::other(message))
        }
    }
}

fn answer_requests(
    recognizer: &mut impl Recognizer,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> io::Result<()> {
    while let Some(request) = read_message::<Request>(input)? {
        let samples = read_samples(input, request.samples)?;
        let answer = Answer::from(recognizer.transcribe(&samples, &request.languages));
        write_message(output, &answer)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use tool_speech::protocol::write_samples;

    use super::*;

    /// Describes what it was asked. Fails for the language `xx`.
    struct Describer;

    impl Recognizer for Describer {
        fn transcribe(
            &mut self,
            samples: &[f32],
            languages: &[String],
        ) -> Result<Transcript, RecognitionError> {
            if languages == ["xx"] {
                return Err(RecognitionError("no such language".into()));
            }
            let text = format!("{samples:?} {}", languages.join("/"));
            Ok(Transcript { text, ..Transcript::default() })
        }
    }

    fn arguments() -> Vec<OsString> {
        let arguments = Arguments { model: "m.bin".into(), silence_model: "s.bin".into(), beam_size: 2 };
        arguments.to_command_line()
    }

    fn load(_: &Arguments) -> Result<Loaded<Describer>, LoadError> {
        let (load, warm_up) = (Duration::from_millis(1500), Duration::from_millis(250));
        Ok(Loaded { recognizer: Describer, load, warm_up })
    }

    fn phrase(samples: &[f32], languages: &[&str]) -> Vec<u8> {
        let languages = languages.iter().map(ToString::to_string).collect();
        let mut wire = Vec::new();
        write_message(&mut wire, &Request { samples: samples.len(), languages }).unwrap();
        write_samples(&mut wire, samples).unwrap();
        wire
    }

    fn next_text(output: &mut &[u8]) -> Result<String, String> {
        let answer: Answer = read_message(output).unwrap().unwrap();
        answer.into_result().map(|transcript| transcript.text).map_err(|error| error.0)
    }

    #[test]
    fn phrases_are_answered_in_order_until_the_input_ends() {
        let phrases = [
            phrase(&[0.5, -0.5], &["ru", "en"]),
            phrase(&[1.0], &["xx"]),
            phrase(&[], &[]),
            phrase(&[0.25], &["en"]),
        ];
        let mut output = Vec::new();
        run(arguments(), load, phrases.concat().as_slice(), &mut output).unwrap();

        let mut output = output.as_slice();
        let ready = Startup::Ready { load_seconds: 1.5, warm_up_seconds: 0.25 };
        assert_eq!(read_message::<Startup>(&mut output).unwrap(), Some(ready));
        assert_eq!(next_text(&mut output), Ok("[0.5, -0.5] ru/en".into()));
        assert_eq!(next_text(&mut output), Err("no such language".into()));
        assert_eq!(next_text(&mut output), Ok("[] ".into()));
        assert_eq!(next_text(&mut output), Ok("[0.25] en".into()));
        assert!(output.is_empty());
    }

    #[test]
    fn the_command_line_reaches_the_loader() {
        let seen = Cell::new(None);
        let load = |arguments: &Arguments| {
            seen.set(Some(arguments.clone()));
            load(arguments)
        };
        run(arguments(), load, io::empty(), io::sink()).unwrap();
        let seen = seen.take().unwrap();
        assert_eq!((seen.model, seen.beam_size), (PathBuf::from("m.bin"), 2));
    }

    #[test]
    fn a_failed_start_is_told_once_and_ends_the_process() {
        let no_card = |_: &Arguments| Err::<Loaded<Describer>, _>(LoadError::device("no card".into()));
        let mut output = Vec::new();
        let error = run(arguments(), no_card, phrase(&[1.0], &[]).as_slice(), &mut output).unwrap_err();
        assert_eq!(error.to_string(), "no card");

        let mut output = output.as_slice();
        let failed = Startup::Failed { kind: FailureKind::Device, message: "no card".into() };
        assert_eq!(read_message::<Startup>(&mut output).unwrap(), Some(failed));
        assert!(output.is_empty());
    }

    #[test]
    fn a_wrong_command_line_is_told_without_loading() {
        let load = |_: &Arguments| -> Result<Loaded<Describer>, LoadError> { panic!("loaded") };
        let mut output = Vec::new();
        run([OsString::from("--color")], load, io::empty(), &mut output).unwrap_err();
        let startup: Startup = read_message(&mut output.as_slice()).unwrap().unwrap();
        assert!(matches!(startup, Startup::Failed { kind: FailureKind::Input, .. }), "{startup:?}");
    }

    #[test]
    fn a_phrase_that_breaks_off_is_an_error() {
        let mut half = phrase(&[1.0, 2.0], &[]);
        half.pop();
        let error = run(arguments(), load, half.as_slice(), io::sink()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }
}
