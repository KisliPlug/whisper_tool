//! A recognition process that follows a script instead of recognizing anything.

use std::fs::{self, File};
use std::io::{self, BufRead, ErrorKind, Write};
use std::path::Path;
use std::{process, thread};

use serde::{Deserialize, Serialize};
use tool_core::speech::Transcript;
use tool_speech::protocol::{Answer, Arguments, Request, read_message, read_samples, write_message};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum Step {
    /// Writes a line, whatever it is.
    Say(String),
    /// Reads a request and does not answer it.
    Listen,
    /// Writes a line to the error output.
    Complain(String),
    Exit(i32),
    /// Does nothing any more, not even when its input ends.
    Hang,
}

/// Takes the script from the place of the silence model: one list of steps for each start.
///
/// After its last step the process answers requests until its input ends, like the real one.
pub(crate) fn run(arguments: &Arguments) {
    let scripts: Vec<Vec<Step>> =
        serde_json::from_slice(&fs::read(&arguments.silence_model).unwrap()).unwrap();
    let (number, _held_until_the_end) = register(arguments.silence_model.parent().unwrap());
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    for step in &scripts[number - 1] {
        follow(step, &mut input, &mut output);
    }
    while let Some((request, samples)) = read_request(&mut input) {
        write_message(&mut output, &describe(arguments, &request, &samples)).unwrap();
    }
}

fn follow(step: &Step, input: &mut impl BufRead, output: &mut impl Write) {
    match step {
        Step::Say(line) => {
            writeln!(output, "{line}").unwrap();
            output.flush().unwrap();
        }
        Step::Listen => {
            read_request(input).unwrap();
        }
        Step::Complain(line) => eprintln!("{line}"),
        Step::Exit(code) => process::exit(*code),
        Step::Hang => loop {
            thread::park();
        },
    }
}

fn read_request(input: &mut impl BufRead) -> Option<(Request, Vec<f32>)> {
    let request: Request = read_message(input).unwrap()?;
    let samples = read_samples(input, request.samples).unwrap();
    Some((request, samples))
}

/// Says what has arrived.
fn describe(arguments: &Arguments, request: &Request, samples: &[f32]) -> Answer {
    let model = arguments.model.file_name().unwrap().display();
    let text = format!(
        "{model}, beam {}, {:?}, {} samples from {:?}",
        arguments.beam_size,
        request.languages,
        samples.len(),
        samples.first()
    );
    Answer::from(Ok(Transcript { text, ..Transcript::default() }))
}

/// Creates the file `start-1`, or the next one, and locks it. The lock ends with the process.
fn register(folder: &Path) -> (usize, File) {
    let mut number = 1;
    loop {
        let path = folder.join(format!("start-{number}"));
        match File::create_new(path) {
            Ok(file) => {
                file.lock().unwrap();
                return (number, file);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => panic!("{error}"),
        }
    }
}
