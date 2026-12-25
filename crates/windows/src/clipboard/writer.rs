//! The steps of every change of the clipboard.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use thiserror::Error;
use tool_os::error_text;
use tool_os::windows::wide;
use windows_sys::Win32::Foundation::HGLOBAL;
use windows_sys::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT, CLIPBOARD_FORMAT};

use super::payload;
use crate::system_calls::Pause;

/// Another program, often a clipboard manager, may keep the clipboard open for a moment. Together the
/// attempts last half a second.
const OPEN_ATTEMPTS: u32 = 51;
const OPEN_RETRY_PAUSE: Duration = Duration::from_millis(10);

#[derive(Debug, Error)]
#[error("{call} failed while setting clipboard text: {}", error_text(.reason))]
pub(crate) struct ClipboardError {
    call: &'static str,
    pub(super) reason: io::Error,
}

fn failed(call: &'static str) -> impl FnOnce(io::Error) -> ClipboardError {
    move |reason| ClipboardError { call, reason }
}

/// Memory in the only form that the clipboard accepts. It has to be freed unless the clipboard has taken it.
pub(crate) struct GlobalMemory {
    pub(crate) handle: HGLOBAL,
    pub(crate) size: usize,
}

pub(crate) trait ClipboardCalls: Pause {
    fn allocate(&self, size: usize) -> io::Result<GlobalMemory>;

    /// Copies the content to the memory, which must be large enough.
    fn fill(&self, memory: &GlobalMemory, content: &[u8]) -> io::Result<()>;

    fn free(&self, memory: GlobalMemory);

    fn open(&self) -> io::Result<()>;

    fn empty(&self) -> io::Result<()>;

    /// The memory belongs to the system after a success.
    fn hand_over(&self, format: CLIPBOARD_FORMAT, memory: &GlobalMemory) -> io::Result<()>;

    fn close(&self);
}

pub(crate) struct ClipboardWriter {
    calls: Box<dyn ClipboardCalls + Send>,
}

impl ClipboardWriter {
    pub(crate) fn new(calls: impl ClipboardCalls + Send + 'static) -> Self {
        Self { calls: Box::new(calls) }
    }

    pub(crate) fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        self.write(CF_UNICODETEXT, &payload::text(text))
    }

    pub(super) fn write_files(&self, files: &[PathBuf]) -> Result<(), ClipboardError> {
        self.write(CF_HDROP, &payload::files(files.iter().map(|file| file_name(file))))
    }

    fn write(&self, format: CLIPBOARD_FORMAT, content: &[u8]) -> Result<(), ClipboardError> {
        let memory = self.calls.allocate(content.len()).map_err(failed("GlobalAlloc"))?;
        let result = self.fill_and_publish(format, &memory, content);
        if result.is_err() {
            self.calls.free(memory);
        }
        result
    }

    fn fill_and_publish(
        &self,
        format: CLIPBOARD_FORMAT,
        memory: &GlobalMemory,
        content: &[u8],
    ) -> Result<(), ClipboardError> {
        // No other program can use the clipboard while it is open, so everything is ready before.
        self.calls.fill(memory, content).map_err(failed("GlobalLock"))?;
        self.open()?;
        let result = self.replace_content(format, memory);
        self.calls.close();
        result
    }

    fn open(&self) -> Result<(), ClipboardError> {
        for _ in 1..OPEN_ATTEMPTS {
            if self.calls.open().is_ok() {
                return Ok(());
            }
            self.calls.pause(OPEN_RETRY_PAUSE);
        }
        self.calls.open().map_err(failed("OpenClipboard"))
    }

    fn replace_content(&self, format: CLIPBOARD_FORMAT, memory: &GlobalMemory) -> Result<(), ClipboardError> {
        self.calls.empty().map_err(failed("EmptyClipboard"))?;
        self.calls.hand_over(format, memory).map_err(failed("SetClipboardData"))
    }
}

/// The name with a zero at the end. Folders from the configuration may contain `/`, which not every
/// program understands when it pastes.
fn file_name(file: &Path) -> Vec<u16> {
    const SLASH: u16 = b'/' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    wide(file).into_iter().map(|unit| if unit == SLASH { BACKSLASH } else { unit }).collect()
}

#[cfg(test)]
mod tests {
    use std::iter;

    use serde_json::{Value, json};
    use tool_fixtures::Case;

    use super::*;
    use crate::recorded_system::{RecordedSystem, call, load, pause, recorded_trace};

    /// What the user sees when another program does not let go of the clipboard.
    const ACCESS_DENIED: i32 = 5;

    fn copy_text(text: &Value, scene: &Value) -> (RecordedSystem, Result<(), ClipboardError>) {
        let system = RecordedSystem::new(scene);
        let result = ClipboardWriter::new(system.clone()).write_text(text.as_str().unwrap());
        (system, result)
    }

    fn copy_files(case: &Case) -> (RecordedSystem, Result<(), ClipboardError>) {
        let system = RecordedSystem::new(&case.input);
        let files = case.input["paths"].as_array().unwrap();
        let files: Vec<PathBuf> = files.iter().map(|file| file.as_str().unwrap().into()).collect();
        let result = ClipboardWriter::new(system.clone()).write_files(&files);
        (system, result)
    }

    fn opened(succeeds: bool) -> Value {
        call("OpenClipboard", &json!([null]), &json!(succeeds))
    }

    fn freed() -> Value {
        call("GlobalFree", &json!([20480]), &Value::Null)
    }

    #[test]
    fn texts_are_copied_as_recorded() {
        for case in load("copy_text_only").iter().filter(|case| case.output["result"].get("ok").is_some()) {
            let (system, result) = copy_text(&case.input["text"], &case.input);
            result.unwrap();
            assert_eq!(system.trace.entries(), recorded_trace(case), "case {}", case.index);
            assert_eq!(system.payload().unwrap(), case.output["payload_hex"], "case {}", case.index);
        }
    }

    /// The recorded program never gave the memory back, and it tried only once to open the clipboard.
    #[test]
    fn a_failure_names_its_step_and_frees_the_memory() {
        for case in load("copy_text_only").iter().filter(|case| case.output["result"].get("ok").is_none()) {
            let mut expected = recorded_trace(case);
            if expected.last() == Some(&opened(false)) {
                let attempts = iter::repeat_n([opened(false), pause(10)], 50).flatten();
                expected.splice(3..3, attempts);
            }
            let (system, result) = copy_text(&case.input["text"], &case.input);
            if system.trace.count("GlobalLock") > 0 {
                expected.push(freed());
            }
            assert_eq!(system.trace.entries(), expected, "case {}", case.index);
            let message = result.unwrap_err().to_string();
            let recorded = case.output["result"]["error"]["message"].as_str().unwrap();
            assert!(message.starts_with(&format!("{recorded}: ")), "case {}: {message}", case.index);
        }
    }

    /// Differences to the recorded program, which used two ways to copy a text.
    const CHANGED: &[(usize, &str)] = &[
        (2, "an empty text is copied, not only the old content removed"),
        (3, "the text is copied as a whole, not only up to the first zero"),
        (5, "the bytes are ready before the clipboard is opened"),
    ];

    #[test]
    fn a_clipboard_in_use_is_tried_again_as_recorded() {
        for case in load("clipboard_copy_pyperclip") {
            let scene = json!({
                "open_failures": case.input["open_failures"],
                "set_clipboard_ok": case.input["set_clipboard_data_fails"] == false,
            });
            let (system, result) = copy_text(&case.input["text"], &scene);
            assert_eq!(system.trace.count("OpenClipboard"), case.output["open_attempts"], "{}", case.input);
            if !CHANGED.iter().any(|(index, _)| *index == case.index) {
                assert_eq!(system.payload().unwrap(), case.output["payload_hex"], "{}", case.input);
            }
            // The recorded program did not notice when the last step failed.
            let has_failed =
                case.input["set_clipboard_data_fails"] == true || case.input["text"] == "always busy";
            assert_eq!(result.is_err(), has_failed, "{}", case.input);
        }
    }

    /// Without the results, which are recorded in another form.
    fn steps(trace: &[Value]) -> Vec<(&Value, &Value)> {
        trace.iter().map(|entry| (&entry["call"], &entry["args"])).collect()
    }

    /// After a failure here the recorded program did something else: it did not try again, it ignored that
    /// `EmptyClipboard` had failed, or it freed the memory while the clipboard was still open.
    const CHANGED_FAILURES: [&str; 3] = ["OpenClipboard", "EmptyClipboard", "SetClipboardData"];

    #[test]
    fn files_are_copied_as_recorded() {
        const RECORDED_HANDLE: u32 = 24576;
        for mut case in load("copy_files") {
            case.input["handle"] = RECORDED_HANDLE.into();
            let (system, result) = copy_files(&case);
            if !case.output["payload_hex"].is_null() {
                assert_eq!(system.payload().unwrap(), case.output["payload_hex"], "case {}", case.index);
            }
            let failing_step = case.input["fail_in"].as_str();
            if !failing_step.is_some_and(|step| CHANGED_FAILURES.contains(&step)) {
                let (played, recorded) = (system.trace.entries(), recorded_trace(&case));
                assert_eq!(steps(&played), steps(&recorded), "case {}", case.index);
            }
            let code = result.err().map(|error| error.reason.raw_os_error().unwrap());
            let expected = failing_step.map(|_| case.input["last_error"].clone());
            assert_eq!(code.map(Value::from), expected, "case {}", case.index);
        }
    }

    #[test]
    fn every_program_understands_the_copied_names() {
        let payload = |file: &str| {
            let system = RecordedSystem::new(&json!({}));
            ClipboardWriter::new(system.clone()).write_files(&[file.into()]).unwrap();
            system.payload().unwrap()
        };
        assert_eq!(payload("C:/records/a b.png"), payload(r"C:\records\a b.png"));
    }

    #[test]
    fn the_message_contains_the_reason() {
        let scene = json!({"open_clipboard_ok": false, "last_error": ACCESS_DENIED});
        let (_, result) = copy_text(&json!("text"), &scene);
        let reason = error_text(&io::Error::from_raw_os_error(ACCESS_DENIED));
        let expected = format!("OpenClipboard failed while setting clipboard text: {reason}");
        assert_eq!(result.unwrap_err().to_string(), expected);
    }
}
