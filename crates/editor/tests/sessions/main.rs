//! Opens and closes editors. The tests let this program start itself a second time as the editor.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

mod fake_editor;
mod tests;

use std::env;
use std::path::Path;
use std::process::ExitCode;

use tool_fixtures::harness;

fn main() -> ExitCode {
    harness::run(tests::TESTS, || {
        let session_folder = env::args_os().nth(1).unwrap();
        fake_editor::play(Path::new(&session_folder));
    })
}
