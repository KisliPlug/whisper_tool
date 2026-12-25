//! Calls of external tools whose arguments are plain text.

use std::ffi::OsStr;
use std::time::Duration;

use tool_core::stop_switch::StopSwitch;
use tool_core::text;
use tool_os::command::{CommandError, CommandOutput, CommandRunner, CommandSpec, OutputMode};

/// A tool can print pages of text when it fails. One line of the log gets this many characters of it.
const LONGEST_MESSAGE: usize = 300;

pub(crate) struct ToolCall<'a> {
    pub(crate) program: &'a str,
    pub(crate) arguments: &'a [&'a str],
    pub(crate) timeout: Duration,
}

impl ToolCall<'_> {
    /// Returns everything that the tool prints. The caller judges the exit code.
    pub(crate) fn ask(&self, commands: &dyn CommandRunner) -> Result<CommandOutput, CommandError> {
        self.build(None, OutputMode::Capture, |command| commands.run(command))
    }

    /// Like `ask`, for a tool that waits for the user. The switch ends it early.
    pub(crate) fn ask_until_stopped(
        &self,
        commands: &dyn CommandRunner,
        stop: &StopSwitch,
    ) -> Result<CommandOutput, CommandError> {
        self.build(None, OutputMode::Capture, |command| commands.run_until_stopped(command, stop))
    }

    /// Runs a tool that has something to say only if it fails.
    pub(crate) fn perform(&self, commands: &dyn CommandRunner) -> Result<(), String> {
        judge(self.ask(commands))
    }

    /// Hands data to a tool. It may leave a process in the background, so its messages are lost.
    pub(crate) fn feed(&self, commands: &dyn CommandRunner, data: &[u8]) -> Result<(), String> {
        judge(self.build(Some(data), OutputMode::Discard, |command| commands.run(command)))
    }

    fn build<T>(
        &self,
        stdin: Option<&[u8]>,
        output: OutputMode,
        run: impl FnOnce(&CommandSpec<'_>) -> T,
    ) -> T {
        let arguments: Vec<_> = self.arguments.iter().map(OsStr::new).collect();
        let Self { program, timeout, .. } = *self;
        run(&CommandSpec { program, arguments: &arguments, stdin, output, timeout })
    }
}

/// What came out of trying several tools that can do the same.
pub(crate) struct Attempts {
    pub(crate) succeeded: bool,
    /// One line for every tool that failed. A tool that is not installed has none.
    pub(crate) failures: Vec<String>,
}

impl Attempts {
    /// The error names what went wrong with every tool, or is `none_installed`.
    pub(crate) fn into_result(self, none_installed: &str) -> Result<(), String> {
        match (self.succeeded, self.failures.is_empty()) {
            (true, _) => Ok(()),
            (false, true) => Err(none_installed.to_owned()),
            (false, false) => Err(self.failures.join("; ")),
        }
    }
}

/// Tries the installed ones of these tools in turn until one of them succeeds.
pub(crate) fn try_in_turn<'a>(
    commands: &dyn CommandRunner,
    tools: impl IntoIterator<Item = &'a ToolCall<'a>>,
    call: impl Fn(&ToolCall<'_>) -> Result<(), String>,
) -> Attempts {
    let mut failures = Vec::new();
    for tool in tools {
        if !commands.is_available(tool.program) {
            continue;
        }
        match call(tool) {
            Ok(()) => return Attempts { succeeded: true, failures },
            Err(reason) => failures.push(format!("{} failed: {reason}", tool.program)),
        }
    }
    Attempts { succeeded: false, failures }
}

fn judge(result: Result<CommandOutput, CommandError>) -> Result<(), String> {
    match result {
        Ok(output) if output.succeeded() => Ok(()),
        Ok(output) => Err(describe_failure(&output)),
        Err(error) => Err(error.to_string()),
    }
}

/// `exit code 1: failed to create display`
pub(crate) fn describe_failure(output: &CommandOutput) -> String {
    let end = output.code.map_or("ended by a signal".to_owned(), |code| format!("exit code {code}"));
    // `hyprctl` prints its errors to the standard output.
    let message = [&output.stderr, &output.stdout].map(|bytes| one_line(bytes));
    match message.iter().find(|message| !message.is_empty()) {
        Some(message) => format!("{end}: {message}"),
        None => end,
    }
}

/// What a tool has printed, short enough for the log.
pub(crate) fn one_line(printed: &[u8]) -> String {
    text::shorten(&String::from_utf8_lossy(printed), LONGEST_MESSAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_fits_into_one_line() {
        let describe = |code, stdout: &str, stderr: &str| {
            describe_failure(&CommandOutput { code, stdout: stdout.into(), stderr: stderr.into() })
        };
        assert_eq!(describe(Some(2), "", ""), "exit code 2");
        assert_eq!(describe(Some(1), "ignored", " no\n display \n"), "exit code 1: no display");
        assert_eq!(describe(Some(4), "Couldn't connect\n", "\n"), "exit code 4: Couldn't connect");
        assert_eq!(describe(None, "", ""), "ended by a signal");
        assert_eq!(describe(Some(1), "", &"x".repeat(2000)).len(), "exit code 1: ".len() + LONGEST_MESSAGE);
    }

    #[test]
    fn all_failures_are_named_if_nothing_works() {
        let attempts = |succeeded, failures: &[&str]| {
            let failures = failures.iter().map(ToString::to_string).collect();
            Attempts { succeeded, failures }.into_result("nothing is installed")
        };
        assert_eq!(attempts(true, &["a failed"]), Ok(()));
        assert_eq!(attempts(false, &["a failed", "b failed"]), Err("a failed; b failed".to_owned()));
        assert_eq!(attempts(false, &[]), Err("nothing is installed".to_owned()));
    }
}
