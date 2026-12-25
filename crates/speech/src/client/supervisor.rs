//! The thread that listens to the recognition process and starts it again when it ends by itself.

use std::io;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tool_core::speech::{EngineEvent, EngineListener};

use super::connection::Connection;
use super::loading::{LoadFailure, ReadyEngine};
use super::process::{EngineOutput, UNEXPECTED_OUTPUT};
use super::restart_budget::RestartBudget;
use crate::protocol::Answer;

/// Gives a driver time to recover.
const RESTART_DELAY: Duration = Duration::from_secs(2);

/// Starts the process on the same device as before.
type Reload = Box<dyn Fn(&Connection) -> Result<ReadyEngine, LoadFailure> + Send>;

pub(super) struct Supervisor {
    connection: Arc<Connection>,
    listener: EngineListener,
    reload: Reload,
    budget: RestartBudget,
    delay: Duration,
}

impl Supervisor {
    pub(super) fn new(connection: Arc<Connection>, listener: EngineListener, reload: Reload) -> Self {
        Self { connection, listener, reload, budget: RestartBudget::default(), delay: RESTART_DELAY }
    }

    /// Lets phrases through to the process and works in the background until the connection is stopped.
    pub(super) fn start(self, engine: ReadyEngine) -> io::Result<()> {
        let thread = thread::Builder::new().name("speech-supervisor".to_owned());
        thread.spawn(move || self.run(engine)).map(drop)
    }

    fn run(mut self, mut engine: ReadyEngine) {
        while self.connection.open(engine.output.process()).is_ok() {
            let reason = self.pass_answers_on(&mut engine.output);
            // It may still run, for example after an answer that nobody has asked for.
            engine.output.process().kill();
            let Some(next) = self.restart(reason) else { return };
            (self.listener)(EngineEvent::Restarted(next.report.clone()));
            engine = next;
        }
    }

    /// Returns why the process is of no use any more.
    fn pass_answers_on(&self, output: &mut EngineOutput) -> String {
        loop {
            let answer = match output.read::<Answer>() {
                Ok(answer) => answer.into_result(),
                Err(reason) => return reason,
            };
            if !self.connection.answer(answer) {
                return UNEXPECTED_OUTPUT.to_owned();
            }
        }
    }

    /// Tries it until the process is ready again. `None` when it never will be.
    fn restart(&mut self, mut reason: String) -> Option<ReadyEngine> {
        self.budget.record_crash(Instant::now());
        loop {
            self.connection.close(&reason).ok()?;
            if self.budget.is_exhausted() {
                self.connection.give_up(reason.clone());
                (self.listener)(EngineEvent::GaveUp { reason });
                return None;
            }
            (self.listener)(EngineEvent::Crashed { reason });
            self.connection.pause(self.delay).ok()?;
            match (self.reload)(&self.connection) {
                Ok(engine) => {
                    self.budget.record_success();
                    return Some(engine);
                }
                Err(LoadFailure::Stopped) => return None,
                Err(LoadFailure::Failed { reason: failure, .. }) => reason = failure,
            }
            self.budget.record_failed_restart(Instant::now());
        }
    }
}

impl Drop for Supervisor {
    /// Nobody may wait for an answer that no thread will read, not even after a panic.
    fn drop(&mut self) {
        self.connection.give_up("the recognition process is not supervised any more".to_owned());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use super::*;

    /// A supervisor that cannot start anything, and its events.
    fn supervisor(connection: &Arc<Connection>) -> (Supervisor, Receiver<EngineEvent>) {
        let (sender, events) = mpsc::channel();
        let listener: EngineListener = Arc::new(move |event| sender.send(event).unwrap());
        let reload: Reload = Box::new(|_| Err(LoadFailure::device("no card".into())));
        let mut supervisor = Supervisor::new(Arc::clone(connection), listener, reload);
        supervisor.delay = Duration::ZERO;
        (supervisor, events)
    }

    #[test]
    fn the_sixth_crash_in_a_minute_is_the_last_one() {
        let connection = Arc::new(Connection::new());
        let (mut supervisor, events) = supervisor(&connection);
        assert!(supervisor.restart("a crash".into()).is_none());

        let crashed = |reason: &str| EngineEvent::Crashed { reason: reason.into() };
        let mut expected = vec![crashed("a crash")];
        expected.extend([(); 4].map(|()| crashed("no card")));
        expected.push(EngineEvent::GaveUp { reason: "no card".into() });
        assert_eq!(events.try_iter().collect::<Vec<_>>(), expected);
        assert_eq!(connection.transcribe(&[], Vec::new()).unwrap_err().0, "no card");
    }

    #[test]
    fn no_phrase_waits_for_a_supervisor_that_is_gone() {
        let connection = Arc::new(Connection::new());
        drop(supervisor(&connection));
        assert!(connection.transcribe(&[], Vec::new()).is_err());
    }
}
