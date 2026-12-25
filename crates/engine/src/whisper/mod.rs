//! Recognition with whisper.cpp. No other module knows the library.

mod decoder;
mod hardware;
mod language;
mod messages;
mod silence;
mod window;

use std::ffi::c_int;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::Instant;

use tool_core::speech::SAMPLE_RATE;
use tool_os::error_text;
use tool_speech::models::is_silence_model;
use tool_speech::protocol::{Arguments, FailureKind, LARGEST_BEAM};
use tool_speech::recognition::{PhraseRecognizer, SilenceCutter as _};

use crate::service::{LoadError, Loaded};
use decoder::Decoder;
use hardware::Hardware;
use silence::SilenceCutter;

/// Every model file starts with this: the word "ggml" as a number.
const MODEL_MARK: [u8; 4] = *b"lmgg";

pub(crate) type WhisperRecognizer = PhraseRecognizer<SilenceCutter, Decoder>;

pub(crate) fn load(arguments: &Arguments) -> Result<Loaded<WhisperRecognizer>, LoadError> {
    messages::show_problems_only();
    let started = Instant::now();
    let beam_size = checked_beam_size(arguments.beam_size)?;
    let model = ModelFile::check(&arguments.model)?;
    let silence_model = checked_silence_model(&arguments.silence_model)?;
    let hardware = Hardware::choose(model.size)?;

    let mut silence_cutter = SilenceCutter::load(silence_model)
        .map_err(|error| LoadError::input(messages::with_reason(format!("{silence_model}: {error}"))))?;
    let mut decoder = Decoder::load(model.path, beam_size, &hardware)
        .map_err(|error| load_error(format!("{}: {error}", model.path)))?;
    let load = started.elapsed();

    let second = vec![0.0; SAMPLE_RATE as usize];
    let warm = silence_cutter.cut(&second).and_then(|_| decoder.warm_up(&second));
    warm.map_err(|error| load_error(error.0))?;
    let recognizer = PhraseRecognizer::new(silence_cutter, decoder);
    Ok(Loaded { recognizer, load, warm_up: started.elapsed() - load })
}

/// Only the beginning of the model file has been checked, so it is as suspicious as the graphics card.
fn load_error(message: String) -> LoadError {
    LoadError { kind: FailureKind::Load, message: messages::with_reason(message) }
}

fn checked_beam_size(beam_size: u32) -> Result<c_int, LoadError> {
    match c_int::try_from(beam_size) {
        Ok(size) if (1..=LARGEST_BEAM).contains(&beam_size) => Ok(size),
        _ => Err(LoadError::input(format!("the beam size {beam_size} is not between 1 and {LARGEST_BEAM}"))),
    }
}

/// A damaged silence model would make whisper.cpp end the process without a word.
fn checked_silence_model(path: &Path) -> Result<&str, LoadError> {
    let content = fs::read(path).map_err(|error| file_error(path, &error_text(&error)))?;
    if is_silence_model(&content) {
        return usable_name(path);
    }
    let message = format!("{}: this is not the silence model, or it is damaged", path.display());
    Err(LoadError { kind: FailureKind::SilenceModel, message })
}

fn usable_name(path: &Path) -> Result<&str, LoadError> {
    path.to_str().ok_or_else(|| file_error(path, "whisper.cpp cannot open a file with this name"))
}

fn file_error(path: &Path, reason: &str) -> LoadError {
    LoadError::input(format!("{}: {reason}", path.display()))
}

struct ModelFile<'a> {
    path: &'a str,
    size: u64,
}

impl<'a> ModelFile<'a> {
    /// whisper.cpp does not say why it cannot load a file.
    fn check(path: &'a Path) -> Result<Self, LoadError> {
        let (start, size) = start_and_size(path).map_err(|error| file_error(path, &error_text(&error)))?;
        if start != MODEL_MARK {
            return Err(file_error(path, "this is not a model of whisper.cpp"));
        }
        Ok(Self { path: usable_name(path)?, size })
    }
}

/// The bytes in the place of the mark. A file can be shorter.
fn start_and_size(path: &Path) -> io::Result<(Vec<u8>, u64)> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    file.take(MODEL_MARK.len() as u64).read_to_end(&mut start)?;
    Ok((start, size))
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    /// A file from the folder that `ENGINE_TEST_CLIPS` names.
    pub(super) fn recording(name: impl AsRef<Path>) -> Vec<f32> {
        let clips = env::var_os("ENGINE_TEST_CLIPS").unwrap();
        let mut file = hound::WavReader::open(Path::new(&clips).join(name)).unwrap();
        file.samples::<i16>().map(|sample| f32::from(sample.unwrap()) / 32_768.0).collect()
    }

    #[test]
    fn the_beam_size_has_limits() {
        assert_eq!(checked_beam_size(1), Ok(1));
        assert_eq!(checked_beam_size(8), Ok(8));
        for wrong in [0, 9, u32::MAX] {
            let error = checked_beam_size(wrong).unwrap_err();
            assert_eq!(error.kind, FailureKind::Input);
            assert!(error.message.contains(&wrong.to_string()), "{}", error.message);
        }
    }

    #[test]
    fn another_file_is_no_model() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let error = ModelFile::check(&path).err().unwrap();
        assert_eq!(error.kind, FailureKind::Input);
        assert!(error.message.ends_with("this is not a model of whisper.cpp"), "{}", error.message);
    }
}
