//! What the application and the recognition process say to each other.
//!
//! A message is one line of JSON. The samples of a phrase follow their request as little-endian `f32`.
//! The process speaks first, with one [`Startup`]. Then it answers each [`Request`] with one [`Answer`]
//! until its input ends.

use std::ffi::OsString;
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tool_core::speech::{RecognitionError, Timings, Transcript};

/// The process follows no more texts at once.
pub const LARGEST_BEAM: u32 = 8;

/// Command line of the process. The device is not among it: there is one build for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    pub model: PathBuf,
    /// The small model that tells speech from silence.
    pub silence_model: PathBuf,
    pub beam_size: u32,
}

const MODEL: &str = "--model";
const SILENCE_MODEL: &str = "--silence-model";
const BEAM_SIZE: &str = "--beam-size";

impl Arguments {
    pub fn to_command_line(&self) -> Vec<OsString> {
        vec![
            MODEL.into(),
            self.model.clone().into(),
            SILENCE_MODEL.into(),
            self.silence_model.clone().into(),
            BEAM_SIZE.into(),
            self.beam_size.to_string().into(),
        ]
    }

    /// Takes the arguments without the name of the program.
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let (mut model, mut silence_model, mut beam_size) = (None, None, None);
        let mut arguments = arguments.into_iter();
        while let Some(name) = arguments.next() {
            let value = arguments.next().ok_or_else(|| format!("{} needs a value", name.display()))?;
            match name.to_str() {
                Some(MODEL) => model = Some(PathBuf::from(value)),
                Some(SILENCE_MODEL) => silence_model = Some(PathBuf::from(value)),
                Some(BEAM_SIZE) => beam_size = value.to_str().and_then(|text| text.parse().ok()),
                _ => return Err(format!("unknown argument {}", name.display())),
            }
        }
        Ok(Self {
            model: model.ok_or_else(|| missing(MODEL))?,
            silence_model: silence_model.ok_or_else(|| missing(SILENCE_MODEL))?,
            beam_size: beam_size.ok_or_else(|| missing(BEAM_SIZE))?,
        })
    }
}

fn missing(name: &str) -> String {
    format!("{name} is missing or not valid")
}

/// Sent once, when the first phrase can be recognized without delay or when that will never be possible.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Startup {
    Ready { load_seconds: f64, warm_up_seconds: f64 },
    Failed { kind: FailureKind, message: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The graphics card cannot be used. The processor might do.
    Device,
    /// The model file or the command line is not usable.
    Input,
    /// The silence model is damaged.
    SilenceModel,
    /// The model could not be loaded. The device may be the reason, and so may a damaged file.
    Load,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// How many samples follow.
    pub samples: usize,
    /// One entry: this language. Several: the most probable of them. None: the model chooses among all it knows.
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Transcript {
        text: String,
        language: Option<String>,
        probability: Option<f64>,
        speech_seconds: f64,
        silence_cutting_ms: f64,
        language_detection_ms: f64,
        decoding_ms: f64,
    },
    /// This phrase could not be recognized. The process goes on.
    Failed { message: String },
}

impl From<Result<Transcript, RecognitionError>> for Answer {
    fn from(result: Result<Transcript, RecognitionError>) -> Self {
        match result {
            Ok(transcript) => Self::Transcript {
                text: transcript.text,
                language: transcript.language,
                probability: transcript.probability,
                speech_seconds: transcript.speech_seconds,
                silence_cutting_ms: transcript.timings.silence_cutting,
                language_detection_ms: transcript.timings.language_detection,
                decoding_ms: transcript.timings.decoding,
            },
            Err(error) => Self::Failed { message: error.0 },
        }
    }
}

impl Answer {
    pub fn into_result(self) -> Result<Transcript, RecognitionError> {
        match self {
            Self::Transcript {
                text,
                language,
                probability,
                speech_seconds,
                silence_cutting_ms,
                language_detection_ms,
                decoding_ms,
            } => Ok(Transcript {
                text,
                language,
                probability,
                speech_seconds,
                timings: Timings {
                    silence_cutting: silence_cutting_ms,
                    language_detection: language_detection_ms,
                    decoding: decoding_ms,
                },
            }),
            Self::Failed { message } => Err(RecognitionError(message)),
        }
    }
}

/// Hands the message over at once.
pub fn write_message(output: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    output.write_all(&line)?;
    output.flush()
}

/// `None` at the end of the input.
pub fn read_message<T: DeserializeOwned>(input: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    if input.read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&line)?))
}

pub fn write_samples(output: &mut impl Write, samples: &[f32]) -> io::Result<()> {
    let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    output.write_all(&bytes)?;
    output.flush()
}

pub fn read_samples(input: &mut impl Read, count: usize) -> io::Result<Vec<f32>> {
    let mut bytes = vec![0; count * size_of::<f32>()];
    input.read_exact(&mut bytes)?;
    let (samples, _) = bytes.as_chunks();
    Ok(samples.iter().map(|sample| f32::from_le_bytes(*sample)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(texts: &[&str]) -> Result<Arguments, String> {
        Arguments::parse(texts.iter().map(OsString::from))
    }

    #[test]
    fn the_command_line_survives_the_way_to_the_process() {
        let sent = Arguments {
            model: PathBuf::from("C:/Models of Анна/large.bin"),
            silence_model: PathBuf::from("silence.bin"),
            beam_size: 5,
        };
        assert_eq!(Arguments::parse(sent.to_command_line()), Ok(sent));
    }

    #[test]
    fn a_wrong_command_line_is_named() {
        assert_eq!(arguments(&["--model"]).unwrap_err(), "--model needs a value");
        assert_eq!(arguments(&["--color", "red"]).unwrap_err(), "unknown argument --color");
        let beam = arguments(&["--model", "a", "--silence-model", "b", "--beam-size", "many"]);
        assert_eq!(beam.unwrap_err(), "--beam-size is missing or not valid");
    }

    #[test]
    fn a_phrase_and_its_request_can_be_read_back() {
        let request = Request { samples: 3, languages: vec!["ru".into(), "en".into()] };
        let mut wire = Vec::new();
        write_message(&mut wire, &request).unwrap();
        write_samples(&mut wire, &[0.0, -1.0, 0.25]).unwrap();
        write_message(&mut wire, &request).unwrap();

        let mut input = wire.as_slice();
        assert_eq!(read_message::<Request>(&mut input).unwrap(), Some(request.clone()));
        assert_eq!(read_samples(&mut input, 3).unwrap(), [0.0, -1.0, 0.25]);
        assert_eq!(read_message::<Request>(&mut input).unwrap(), Some(request));
        assert_eq!(read_message::<Request>(&mut input).unwrap(), None);
    }

    #[test]
    fn an_answer_keeps_every_field_and_stays_on_one_line() {
        let transcript = Transcript {
            text: "две\nстроки".into(),
            language: Some("ru".into()),
            probability: Some(0.97),
            speech_seconds: 1.5,
            timings: Timings { silence_cutting: 12.5, language_detection: 240.0, decoding: 431.0 },
        };
        let mut wire = Vec::new();
        write_message(&mut wire, &Answer::from(Ok(transcript.clone()))).unwrap();
        assert_eq!(wire.iter().filter(|&&byte| byte == b'\n').count(), 1);
        let answer: Answer = read_message(&mut wire.as_slice()).unwrap().unwrap();
        assert_eq!(answer.into_result(), Ok(transcript));
    }

    #[test]
    fn half_a_message_is_an_error() {
        let result = read_message::<Answer>(&mut &b"{\"failed\":{\"mess"[..]);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
}
