//! The messages of whisper.cpp. It describes every phrase in several lines, and only few of them matter.

use std::ffi::{CStr, c_char, c_void};
use std::io::{self, Write};
use std::mem;
use std::ptr;
use std::sync::Mutex;

use tool_core::mutex::lock;
use whisper_rs::whisper_rs_sys::{self as sys, ggml_log_level as Level};

const WARNING: Level = sys::ggml_log_level_GGML_LOG_LEVEL_WARN;
const ERROR: Level = sys::ggml_log_level_GGML_LOG_LEVEL_ERROR;
/// The rest of the message before.
const CONTINUED: Level = sys::ggml_log_level_GGML_LOG_LEVEL_CONT;

static PROBLEMS: Mutex<Problems> = Mutex::new(Problems::none());

/// From now on only warnings and errors come to the error output.
pub(super) fn show_problems_only() {
    // SAFETY: the function exists as long as the program, needs no data and does not panic.
    unsafe { whisper_rs::set_log_callback(Some(receive), ptr::null_mut()) };
}

/// whisper.cpp also reports an error when it stops because this program wants it to.
pub(super) fn ignore_next_error() {
    lock(&PROBLEMS).ignores_next_error = true;
}

/// Adds the reason to a message. The functions of the library only tell that something has failed.
pub(super) fn with_reason(message: String) -> String {
    match &lock(&PROBLEMS).first_error {
        Some(reason) => format!("{message}: {reason}"),
        None => message,
    }
}

extern "C" fn receive(level: Level, text: *const c_char, _data: *mut c_void) {
    // SAFETY: the library passes a text that ends with a zero and exists during the call.
    let text = unsafe { CStr::from_ptr(text) };
    if lock(&PROBLEMS).take(level, &text.to_string_lossy()) {
        // Nobody could be told that the error output does not work.
        let _ = io::stderr().write_all(text.to_bytes());
    }
}

struct Problems {
    /// Whether the latest message was one. The library may continue it.
    is_open: bool,
    /// Mostly the reason for all later ones.
    first_error: Option<String>,
    ignores_next_error: bool,
}

impl Problems {
    const fn none() -> Self {
        Self { is_open: false, first_error: None, ignores_next_error: false }
    }

    /// Whether the message belongs to a problem.
    fn take(&mut self, level: Level, text: &str) -> bool {
        if level == CONTINUED {
            return self.is_open;
        }
        let is_error = level == ERROR && !mem::take(&mut self.ignores_next_error);
        if is_error {
            self.first_error.get_or_insert_with(|| text.trim().to_owned());
        }
        self.is_open = is_error || level == WARNING;
        self.is_open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFORMATION: Level = sys::ggml_log_level_GGML_LOG_LEVEL_INFO;

    #[test]
    fn only_problems_pass_and_the_first_error_is_remembered() {
        let mut problems = Problems::none();
        assert!(!problems.take(INFORMATION, "loading the model\n"));
        assert!(!problems.take(CONTINUED, "....\n"));
        assert!(problems.take(WARNING, "the driver is old\n"));
        assert_eq!(problems.first_error, None);
        assert!(problems.take(ERROR, "failed to initialize CUDA: unknown error"));
        assert!(problems.take(CONTINUED, "\n"));
        assert!(problems.take(ERROR, "no backend\n"));
        assert!(!problems.take(INFORMATION, "done\n"));
        assert_eq!(problems.first_error.as_deref(), Some("failed to initialize CUDA: unknown error"));
    }

    #[test]
    fn an_expected_error_is_no_problem() {
        let mut problems = Problems { ignores_next_error: true, ..Problems::none() };
        assert!(!problems.take(INFORMATION, "a new phrase\n"));
        assert!(problems.take(WARNING, "the phrase is short\n"));
        assert!(!problems.take(ERROR, "failed to encode"));
        assert!(!problems.take(CONTINUED, "\n"));
        assert_eq!(problems.first_error, None);
        assert!(problems.take(ERROR, "failed to decode\n"));
        assert_eq!(problems.first_error.as_deref(), Some("failed to decode"));
    }
}
