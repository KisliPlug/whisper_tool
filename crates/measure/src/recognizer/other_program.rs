//! Any program that answers requests line by line, see `docs/rtx-asr-benchmark.md`.

use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::{Deserialize, Serialize};
use tool_os::error_text;

use super::{Facts, Recognizer};
use crate::corpus::{Category, Clip};

pub struct OtherProgram {
    process: Child,
    requests: ChildStdin,
    answers: BufReader<ChildStdout>,
    facts: Facts,
}

#[derive(Serialize)]
struct Request<'a> {
    wav: &'a Path,
    /// The key of the application that stands for the kind of speech.
    mode: &'static str,
}

#[derive(Deserialize)]
struct Answer {
    status: String,
    #[serde(default)]
    text: String,
    error: Option<String>,
    #[serde(default)]
    model_load_ms: f64,
    engine: Option<String>,
    backend: Option<String>,
}

impl OtherProgram {
    pub fn start(program: &OsStr, arguments: &[OsString]) -> Result<Self, String> {
        let mut command = Command::new(program);
        command.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut process = command
            .spawn()
            .map_err(|error| format!("{} cannot be started: {}", program.display(), error_text(&error)))?;
        let requests = process.stdin.take().expect("the input is a pipe");
        let answers = BufReader::new(process.stdout.take().expect("the output is a pipe"));
        Ok(Self { process, requests, answers, facts: Facts::default() })
    }

    fn ask(&mut self, request: &Request<'_>) -> io::Result<Answer> {
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.requests.write_all(line.as_bytes())?;
        self.requests.flush()?;
        line.clear();
        if self.answers.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_str(&line)?)
    }
}

impl Recognizer for OtherProgram {
    fn transcribe(&mut self, clip: &Clip) -> Result<String, String> {
        let mode = if clip.category == Category::Command { "f19" } else { "f21" };
        let answer = self.ask(&Request { wav: &clip.audio, mode });
        let answer = answer.map_err(|error| format!("{}: {}", clip.id, error_text(&error)))?;
        if !["ok", "no_speech", "silence"].contains(&answer.status.as_str()) {
            return Err(format!("{}: {}", clip.id, answer.error.unwrap_or(answer.status)));
        }
        self.facts = Facts { engine: answer.engine, device: answer.backend, load_ms: answer.model_load_ms };
        Ok(answer.text)
    }

    fn facts(&self) -> Facts {
        self.facts.clone()
    }
}

impl Drop for OtherProgram {
    fn drop(&mut self) {
        // All answers are there. Both fail only when the program has ended by itself.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
