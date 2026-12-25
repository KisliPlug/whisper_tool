//! The client against a real process.
//!
//! The tests let this program start itself a second time as the recognition process.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

mod fixture;
mod loading;
mod recognition;
mod scripted_engine;
mod stopping;

use std::env;
use std::process::ExitCode;

use tool_fixtures::harness;
use tool_speech::protocol::Arguments;

fn main() -> ExitCode {
    harness::run(&[loading::TESTS, recognition::TESTS, stopping::TESTS].concat(), || {
        scripted_engine::run(&Arguments::parse(env::args_os().skip(1)).unwrap());
    })
}
