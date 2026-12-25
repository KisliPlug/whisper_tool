//! The standard output and the error output.
//!
//! `println!` ends the program when nobody reads its output any more. These functions go on without the reader.

use std::io::{self, Write};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_os::error_output;
use whisper_tool::runtime::platform::ProgramLog;

pub(crate) fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

pub(crate) fn print_error(line: &str) {
    error_output::write_line(line);
}

/// The log of a program that has no log file.
pub(crate) struct ErrorOutput;

impl ActivityLog for ErrorOutput {
    fn write(&self, _: Severity, line: &str) {
        print_error(line);
    }
}

impl ProgramLog for ErrorOutput {
    fn line(&self, text: &str) {
        print_error(text);
    }
}
