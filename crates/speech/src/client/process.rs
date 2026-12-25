//! The recognition process as the operating system sees it: start, pipes, end.

use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use tool_core::mutex::lock;
use tool_os::command::detach_from_terminal;
use tool_os::error_output;
#[cfg(windows)]
use tool_os::windows::{ProcessGroup, suppress_error_dialogs};

use crate::protocol::{Request, read_message, write_message, write_samples};

pub(super) const UNEXPECTED_OUTPUT: &str = "the recognition process has sent something unexpected";

/// How long a process may take to disappear once nothing holds it back.
const LAST_MOMENT: Duration = Duration::from_millis(300);

/// A running process. It is ended together with this value.
pub(super) struct EngineProcess {
    child: Mutex<Child>,
    /// `None` when there will be no further request.
    input: Mutex<Option<ChildStdin>>,
    /// Ends the process together with this program, however that ends. A process that hangs would not notice
    /// the end of its input.
    #[cfg(windows)]
    _group: Option<ProcessGroup>,
}

impl EngineProcess {
    /// Starts the program. Its error output goes to the log.
    pub(super) fn start(command: &mut Command, errors: &ErrorLog) -> io::Result<EngineOutput> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(errors.as_output());
        detach_from_terminal(command);
        #[cfg(windows)]
        suppress_error_dialogs();
        let mut child = command.spawn()?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let process = Self {
            input: Mutex::new(child.stdin.take()),
            #[cfg(windows)]
            _group: group_of(&child),
            child: Mutex::new(child),
        };
        Ok(EngineOutput { process: Arc::new(process), pipe: BufReader::new(output) })
    }

    pub(super) fn send(&self, request: &Request, samples: &[f32]) -> io::Result<()> {
        let mut input = lock(&self.input);
        let input = input.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        write_message(input, request)?;
        write_samples(input, samples)
    }

    /// Ends the process at once.
    pub(super) fn kill(&self) {
        self.terminate();
        self.wait(LAST_MOMENT);
    }

    /// Tells the process that nothing more will come, and ends it when that does not help in time.
    pub(super) fn finish(&self, patience: Duration) {
        self.close_input();
        if self.wait(patience).is_none() {
            self.kill();
        }
    }

    fn terminate(&self) {
        // The only possible error is that the process has ended already.
        let _ = lock(&self.child).kill();
    }

    fn close_input(&self) {
        let input = match self.input.try_lock() {
            Ok(mut input) => input.take(),
            Err(TryLockError::Poisoned(input)) => input.into_inner().take(),
            // Somebody is still writing. The process has to be ended by force then.
            Err(TryLockError::WouldBlock) => None,
        };
        drop(input);
    }

    /// The exit status, or `None` when the process has not ended in time.
    fn wait(&self, limit: Duration) -> Option<ExitStatus> {
        /// Shorter than anybody would notice, and the lock is free in between.
        const INTERVAL: Duration = Duration::from_millis(10);
        let start = Instant::now();
        loop {
            // Without an answer of the system there is nothing better to do than to wait on.
            let status = lock(&self.child).try_wait().ok().flatten();
            if status.is_some() || start.elapsed() >= limit {
                return status;
            }
            thread::sleep(INTERVAL);
        }
    }

    /// Says why the process has closed its output.
    fn describe_end(&self) -> String {
        /// The output closes a moment before the exit status is known. On a busy computer that takes longer.
        const LIMIT: Duration = Duration::from_secs(5);
        const MISSING_LIBRARY: i32 = if cfg!(windows) { 0xC000_0135_u32.cast_signed() } else { 127 };
        match self.wait(LIMIT) {
            Some(status) if status.code() == Some(MISSING_LIBRARY) => {
                format!("a library of the recognition program is missing ({status})")
            }
            Some(status) => format!("the recognition process has ended ({status})"),
            None => "the recognition process has closed its output".to_owned(),
        }
    }
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

/// A group that contains the process.
#[cfg(windows)]
fn group_of(child: &Child) -> Option<ProcessGroup> {
    let group = ProcessGroup::new().ok()?;
    // A process that has ended already cannot be added. The group is a precaution, so the start goes on.
    group.add(child).ok()?;
    Some(group)
}

/// What the process says. Only one thread listens.
pub(super) struct EngineOutput {
    process: Arc<EngineProcess>,
    pipe: BufReader<ChildStdout>,
}

impl EngineOutput {
    pub(super) fn process(&self) -> &Arc<EngineProcess> {
        &self.process
    }

    /// Waits for the next message. The error says why there will not be any.
    pub(super) fn read<T: DeserializeOwned>(&mut self) -> Result<T, String> {
        match read_message(&mut self.pipe) {
            Ok(Some(message)) => Ok(message),
            Ok(None) => Err(self.process.describe_end()),
            // It has ended in the middle of a line.
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Err(self.process.describe_end()),
            // The text of the error could contain dictated text.
            Err(_) => Err(UNEXPECTED_OUTPUT.to_owned()),
        }
    }
}

/// Takes everything that the process writes to its error output.
#[derive(Clone, Debug)]
pub(super) struct ErrorLog {
    /// `None` stands for our own error output.
    path: Option<PathBuf>,
}

impl ErrorLog {
    pub(super) fn new(path: Option<PathBuf>) -> Self {
        Self { path }
    }

    /// Adds a line.
    pub(super) fn note(&self, text: &str) {
        let Some(mut file) = self.file() else { return error_output::write_line(text) };
        // Nobody could be told that the error log does not work.
        let _ = file.write_all(format!("{text}\n").as_bytes());
    }

    /// Several processes may write at the same time, because everything goes to the end of the file.
    fn file(&self) -> Option<File> {
        // A file that cannot be opened is replaced by our own error output.
        OpenOptions::new().create(true).append(true).open(self.path.as_ref()?).ok()
    }

    fn as_output(&self) -> Stdio {
        self.file().map_or_else(error_output::inherit, Stdio::from)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tool_fixtures::SLEEPER;

    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn start(command: &mut Command) -> EngineOutput {
        let folder = tempfile::tempdir().unwrap();
        EngineProcess::start(command, &ErrorLog::new(Some(folder.path().join("errors.log")))).unwrap()
    }

    #[test]
    fn the_end_of_the_input_lets_a_process_end_by_itself() {
        // It reads everything before it writes the first line.
        let output = start(&mut Command::new("sort"));
        output.process().finish(MINUTE);
        assert!(output.process().wait(MINUTE).unwrap().success());
    }

    #[test]
    fn a_process_that_does_not_listen_is_ended() {
        let (program, arguments) = SLEEPER;
        let output = start(Command::new(program).args(arguments));
        output.process().finish(Duration::ZERO);
        assert!(!output.process().wait(MINUTE).unwrap().success());
    }

    #[test]
    fn a_note_does_not_replace_older_ones() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("errors.log");
        fs::write(&path, "first\n").unwrap();
        ErrorLog::new(Some(path.clone())).note("second");
        assert_eq!(fs::read_to_string(path).unwrap(), "first\nsecond\n");
    }
}
