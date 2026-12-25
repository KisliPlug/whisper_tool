//! Keeps programs from taking the focus, through the option of Hyprland that allows it to them.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use thiserror::Error;
use tool_core::activity_log::ActivityLog;
use tool_core::focus_guard::{FocusGuard, FocusReport};
use tool_core::mutex;
use tool_os::command::{CommandRunner, SystemCommands};

use crate::focus_reports as reports;
use crate::tool_call::{ToolCall, describe_failure, one_line};

/// Whether a program that asks for the focus gets it.
const OPTION: &str = "misc:focus_on_activate";

/// Everything that happens is in the reports, so the log is not needed here.
pub fn focus_guard(_log: Arc<dyn ActivityLog>) -> Box<dyn FocusGuard> {
    Box::new(CompositorFocusGuard::new(Arc::new(SystemCommands)))
}

/// Why the option has not been changed, in words for the log.
#[derive(Debug, Error)]
pub(crate) enum FocusLockError {
    /// The value cannot be read, usually because this is not Hyprland.
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Refused(String),
}

#[derive(Clone, Copy)]
enum State {
    Unlocked,
    /// `previous` is the value before the lock. Hyprland itself starts with `false`; then nothing was
    /// changed, and nothing may be put back.
    Locked {
        previous: bool,
    },
}

pub struct CompositorFocusGuard {
    commands: Arc<dyn CommandRunner>,
    state: Mutex<State>,
}

impl CompositorFocusGuard {
    pub fn new(commands: Arc<dyn CommandRunner>) -> Self {
        Self { commands, state: Mutex::new(State::Unlocked) }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // The state changes in one step, so a panic cannot leave it half changed.
        mutex::lock(&self.state)
    }

    /// Returns the value before the lock. A second lock changes nothing.
    fn lock(&self, state: &mut State) -> Result<bool, FocusLockError> {
        if let State::Locked { previous } = *state {
            return Ok(previous);
        }
        let previous = read_option(&*self.commands)?;
        if previous {
            write_option(&*self.commands, false)?;
        }
        *state = State::Locked { previous };
        Ok(previous)
    }

    /// Returns whether something had to be put back. After an error the lock is still there, so that the
    /// end of the program tries it again.
    fn unlock(&self, state: &mut State) -> Result<bool, FocusLockError> {
        let State::Locked { previous } = *state else { return Ok(false) };
        if previous {
            write_option(&*self.commands, true)?;
        }
        *state = State::Unlocked;
        Ok(previous)
    }
}

impl FocusGuard for CompositorFocusGuard {
    fn enable(&self) -> FocusReport {
        match self.lock(&mut self.state()) {
            Ok(previous) => reports::enabled_at_start(previous),
            Err(error) => reports::enable_at_start_failed(&error),
        }
    }

    fn toggle(&self) -> FocusReport {
        let mut state = self.state();
        let result = match *state {
            State::Unlocked => self.lock(&mut state).map(reports::enabled),
            State::Locked { .. } => self.unlock(&mut state).map(reports::disabled),
        };
        result.unwrap_or_else(|error| reports::toggle_failed(&error))
    }

    fn restore(&self) -> Option<FocusReport> {
        match self.unlock(&mut self.state()) {
            Ok(false) => None,
            Ok(true) => Some(FocusReport::restored_at_exit()),
            Err(error) => Some(FocusReport::restore_failed(error)),
        }
    }
}

fn hyprctl<'a>(arguments: &'a [&'a str]) -> ToolCall<'a> {
    ToolCall { program: "hyprctl", arguments, timeout: Duration::from_secs(2) }
}

/// Newer versions answer with `"bool": true`, older ones with `"int": 1`.
fn read_option(commands: &dyn CommandRunner) -> Result<bool, FocusLockError> {
    let failed =
        |reason: String| FocusLockError::Unavailable(format!("hyprctl getoption {OPTION} failed: {reason}"));
    let output =
        hyprctl(&["getoption", OPTION, "-j"]).ask(commands).map_err(|error| failed(error.to_string()))?;
    if !output.succeeded() {
        return Err(failed(describe_failure(&output)));
    }
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let number = || answer["int"].as_i64().map(|number| number != 0);
    let value = answer["bool"].as_bool().or_else(number);
    value.ok_or_else(|| failed(format!("unexpected answer: {}", one_line(&output.stdout))))
}

/// The Lua configuration understands only the first request, the older format only the second one.
fn write_option(commands: &dyn CommandRunner, value: bool) -> Result<(), FocusLockError> {
    let script = format!("hl.config({{ misc = {{ focus_on_activate = {value} }} }})");
    let value = value.to_string();
    let mut refusals = Vec::new();
    for request in [&["eval", &script][..], &["keyword", OPTION, &value]] {
        match send_request(commands, request) {
            Ok(()) => return Ok(()),
            Err(reason) => refusals.push(format!("hyprctl {} failed: {reason}", request.join(" "))),
        }
    }
    Err(FocusLockError::Refused(refusals.join("; ")))
}

/// A refusal has the exit code 0 as well. Only the answer tells the difference.
fn send_request(commands: &dyn CommandRunner, request: &[&str]) -> Result<(), String> {
    let output = hyprctl(request).ask(commands).map_err(|error| error.to_string())?;
    let answer = one_line(&output.stdout);
    match answer.as_str() {
        "ok" => Ok(()),
        "" => Err(describe_failure(&output)),
        _ => Err(answer),
    }
}
