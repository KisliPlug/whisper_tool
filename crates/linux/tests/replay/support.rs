//! Scripted tools, recorded values, and lists that other threads fill.

use std::iter;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::Value;
use tool_core::activity_log::{ActivityLog, Severity};
use tool_fixtures::Case;
use tool_os::command::{CommandError, CommandOutput, CommandRunner, CommandSpec, OutputMode};

/// Enough for the busiest computer.
pub(crate) const LONG: Duration = Duration::from_secs(60);

pub(crate) fn load(name: &str) -> Vec<Case> {
    tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name)
}

/// Replays a file of this crate.
pub(crate) fn replay(name: &str, changed: &[(usize, &str)], check: impl FnMut(Case)) {
    tool_fixtures::replay(env!("CARGO_MANIFEST_DIR"), name, changed, check);
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("{value} is not a text"))
}

pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap_or_else(|| panic!("{value} is not a list"))
}

pub(crate) fn texts(value: &Value) -> Vec<&str> {
    list(value).iter().map(text).collect()
}

pub(crate) fn from_base64(value: &Value) -> Vec<u8> {
    BASE64_STANDARD.decode(text(value)).expect("base64")
}

pub(crate) fn from_hex(value: &Value) -> Vec<u8> {
    let digit = |digit: char| digit.to_digit(16).expect("a hexadecimal digit") as u8;
    let digits: Vec<_> = text(value).chars().map(digit).collect();
    digits.chunks(2).map(|pair| pair[0] * 16 + pair[1]).collect()
}

/// A list that other threads fill.
pub(crate) struct Recorder<T> {
    entries: Mutex<Vec<T>>,
    changed: Condvar,
}

impl<T> Default for Recorder<T> {
    fn default() -> Self {
        Self { entries: Mutex::new(Vec::new()), changed: Condvar::new() }
    }
}

impl<T: Clone> Recorder<T> {
    pub(crate) fn push(&self, entry: T) {
        self.entries().push(entry);
        self.changed.notify_all();
    }

    pub(crate) fn all(&self) -> Vec<T> {
        self.entries().clone()
    }

    /// Waits until there are this many entries.
    pub(crate) fn wait_for(&self, count: usize) -> Vec<T> {
        let too_few = |entries: &mut Vec<T>| entries.len() < count;
        let waited = self.changed.wait_timeout_while(self.entries(), LONG, too_few);
        let (entries, limit) = waited.unwrap_or_else(PoisonError::into_inner);
        assert!(!limit.timed_out(), "only {} of {count} entries have arrived", entries.len());
        entries.clone()
    }

    fn entries(&self) -> MutexGuard<'_, Vec<T>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) type Log = Recorder<(Severity, String)>;

impl ActivityLog for Log {
    fn write(&self, severity: Severity, line: &str) {
        self.push((severity, line.to_owned()));
    }
}

/// One start of a tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    /// The program, then its arguments.
    pub(crate) command: Vec<String>,
    pub(crate) stdin: Option<Vec<u8>>,
    pub(crate) output: OutputMode,
    pub(crate) timeout: Duration,
}

impl Call {
    fn new(command: &CommandSpec<'_>) -> Self {
        let arguments = command.arguments.iter().map(|argument| argument.to_string_lossy().into_owned());
        Self {
            command: iter::once(command.program.to_owned()).chain(arguments).collect(),
            stdin: command.stdin.map(<[u8]>::to_vec),
            output: command.output,
            timeout: command.timeout,
        }
    }

    pub(crate) fn recorded(call: &Value) -> Self {
        let input = &call["stdin"];
        let plain_input = || input["text"].as_str().map(|text| text.as_bytes().to_vec());
        Self {
            command: texts(&call["argv"]).into_iter().map(str::to_owned).collect(),
            stdin: input.get("base64").map(from_base64).or_else(plain_input),
            output: if call["capture_output"] == true { OutputMode::Capture } else { OutputMode::Discard },
            timeout: Duration::from_secs(call["timeout_s"].as_u64().expect("whole seconds")),
        }
    }

    pub(crate) fn program(&self) -> &str {
        &self.command[0]
    }
}

pub(crate) fn recorded_calls(calls: &Value) -> Vec<Call> {
    list(calls).iter().map(Call::recorded).collect()
}

pub(crate) fn programs(calls: &[Call]) -> Vec<&str> {
    calls.iter().map(Call::program).collect()
}

pub(crate) type Answer = Result<CommandOutput, CommandError>;

/// Of a tool that succeeds.
pub(crate) fn prints(output: impl Into<Vec<u8>>) -> Answer {
    Ok(CommandOutput { code: Some(0), stdout: output.into(), stderr: Vec::new() })
}

pub(crate) fn fails(message: &str) -> Answer {
    Ok(CommandOutput { code: Some(1), stdout: Vec::new(), stderr: message.into() })
}

/// What the recorded answer does not mention is 0 or empty.
pub(crate) fn recorded_answer(answer: &Value) -> Answer {
    match answer["raise"].as_str() {
        None => {}
        Some("TimeoutExpired") => return Err(CommandError::TimedOut),
        Some("FileNotFoundError") => return Err(CommandError::NotFound),
        Some(other) => panic!("unknown failure {other}"),
    }
    let printed = |stream: &str| match answer.get(format!("{stream}_base64")) {
        Some(encoded) => from_base64(encoded),
        None => answer[stream].as_str().unwrap_or_default().into(),
    };
    let code = answer["returncode"].as_i64().unwrap_or_default() as i32;
    Ok(CommandOutput { code: Some(code), stdout: printed("stdout"), stderr: printed("stderr") })
}

/// Stands for the tools of a desktop and remembers how they were called.
pub(crate) struct ScriptedTools {
    installed: Vec<String>,
    answer: Box<dyn Fn(&Call) -> Answer + Send + Sync>,
    pub(crate) calls: Recorder<Call>,
}

impl ScriptedTools {
    pub(crate) fn new(
        installed: &[&str],
        answer: impl Fn(&Call) -> Answer + Send + Sync + 'static,
    ) -> Arc<Self> {
        let installed = installed.iter().map(ToString::to_string).collect();
        Arc::new(Self { installed, answer: Box::new(answer), calls: Recorder::default() })
    }

    /// The tools of a recorded case. Some files keep the answers under `results`, others next to `tools`.
    pub(crate) fn recorded(input: &Value) -> Arc<Self> {
        let answers = input.get("results").unwrap_or(input).clone();
        Self::new(&texts(&input["tools"]), move |call| recorded_answer(&answers[call.program()]))
    }
}

/// Tools that hang until the second value is dropped.
pub(crate) fn stuck_tools(installed: &[&str]) -> (Arc<ScriptedTools>, Sender<()>) {
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let tools = ScriptedTools::new(installed, move |_| {
        // Nothing is ever sent. The error comes when the other side is gone.
        let _ = gate.lock().unwrap_or_else(PoisonError::into_inner).recv();
        prints("")
    });
    (tools, release)
}

impl CommandRunner for ScriptedTools {
    fn is_available(&self, program: &str) -> bool {
        self.installed.iter().any(|installed| installed == program)
    }

    fn run(&self, command: &CommandSpec<'_>) -> Answer {
        if !self.is_available(command.program) {
            return Err(CommandError::NotFound);
        }
        let call = Call::new(command);
        self.calls.push(call.clone());
        let answer = (self.answer)(&call)?;
        Ok(match command.output {
            OutputMode::Capture => answer,
            // Nobody gets to see what the tool has printed.
            OutputMode::Discard => CommandOutput { code: answer.code, ..CommandOutput::default() },
        })
    }
}
