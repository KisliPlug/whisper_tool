//! Shows one screenshot for editing. The application starts this program while the user still marks a region. It
//! sends the screenshot to the standard input, and finds the outcome in the folder that it names.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::env;
use std::path::Path;
use std::process::ExitCode;

use tool_annotator::arrival::Arrival;
use tool_annotator::outcome::leave_outcome;
use tool_annotator::window;
use tool_editor::exchange::receive_screenshot;
use tool_os::error_text;

const WRONG_USE: u8 = 2;

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let (Some(folder), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: whisper-annotator <folder for the outcome> < screenshot.ppm");
        return ExitCode::from(WRONG_USE);
    };
    match edit(Path::new(&folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("whisper-annotator: {reason}");
            ExitCode::FAILURE
        }
    }
}

fn edit(folder: &Path) -> Result<(), String> {
    let screenshot = Arrival::start(receive_screenshot).map_err(|error| error_text(&error))?;
    leave_outcome(folder, |deliver| window::run(screenshot, deliver))
}
