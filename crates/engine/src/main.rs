//! The recognition process: whisper.cpp behind the protocol of `tool-speech`.

mod service;
mod whisper;

use std::env;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    match service::run(env::args_os().skip(1), whisper::load, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("whisper-engine: {error}");
            ExitCode::FAILURE
        }
    }
}
