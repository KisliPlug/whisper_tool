//! Bringing the recognition process to the point where it takes phrases.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use tool_core::speech::{Device, LoadReport, StartFailure};
use tool_os::error_text;

use super::connection::{Connection, Stopped};
use super::process::{EngineOutput, EngineProcess, ErrorLog};
use crate::protocol::{Arguments, FailureKind, Startup};

/// What to start. It stays the same when the process has to be started again.
pub(super) struct LoadPlan {
    pub(super) program: PathBuf,
    pub(super) arguments: Arguments,
    /// Name from the configuration.
    pub(super) model: String,
    pub(super) device: Device,
    pub(super) compute: &'static str,
    pub(super) errors: ErrorLog,
}

/// A process that is ready for the first phrase.
pub(super) struct ReadyEngine {
    pub(super) output: EngineOutput,
    pub(super) report: LoadReport,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum LoadFailure {
    Stopped,
    Failed { kind: FailureKind, reason: String },
}

impl LoadFailure {
    /// Another device might do.
    pub(super) fn device(reason: String) -> Self {
        Self::Failed { kind: FailureKind::Device, reason }
    }

    /// No device would help.
    pub(super) fn input(reason: String) -> Self {
        Self::Failed { kind: FailureKind::Input, reason }
    }
}

impl From<Stopped> for LoadFailure {
    fn from(_: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<StartFailure> for LoadFailure {
    /// For model files that cannot be fetched.
    fn from(failure: StartFailure) -> Self {
        match failure {
            StartFailure::Stopped => Self::Stopped,
            StartFailure::Invalid(reason) | StartFailure::Failed(reason) => Self::input(reason),
        }
    }
}

impl From<LoadFailure> for StartFailure {
    fn from(failure: LoadFailure) -> Self {
        match failure {
            LoadFailure::Stopped => Self::Stopped,
            LoadFailure::Failed { reason, .. } => Self::Failed(reason),
        }
    }
}

impl LoadPlan {
    /// Starts the process and waits until it is ready. A stop of the connection ends the waiting.
    pub(super) fn run(&self, connection: &Connection) -> Result<ReadyEngine, LoadFailure> {
        let mut command = Command::new(&self.program);
        command.args(self.arguments.to_command_line());
        let mut output = EngineProcess::start(&mut command, &self.errors).map_err(|error| {
            let error = error_text(&error);
            LoadFailure::device(format!("{} cannot be started: {error}", self.program.display()))
        })?;
        connection.begin(output.process())?;
        let failure = match output.read() {
            Ok(Startup::Ready { load_seconds, warm_up_seconds }) => {
                return Ok(ReadyEngine { output, report: self.report(load_seconds, warm_up_seconds) });
            }
            Ok(Startup::Failed { kind, message }) => LoadFailure::Failed { kind, reason: message },
            // It has ended while it loaded the files, so one of them may be the reason.
            Err(reason) => LoadFailure::Failed { kind: FailureKind::Load, reason },
        };
        output.process().kill();
        // A stop has ended the process. The reason above only says how.
        Err(if connection.is_stopped() { LoadFailure::Stopped } else { failure })
    }

    fn report(&self, load_seconds: f64, warm_up_seconds: f64) -> LoadReport {
        // Only a broken program would send a negative or an endless time.
        let duration = |seconds| Duration::try_from_secs_f64(seconds).unwrap_or_default();
        LoadReport {
            model: self.model.clone(),
            device: self.device,
            compute: self.compute.to_owned(),
            load: duration(load_seconds),
            warm_up: duration(warm_up_seconds),
        }
    }
}
