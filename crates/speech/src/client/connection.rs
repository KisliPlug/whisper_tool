//! What the callers, the supervising thread and the one who stops everything have in common.

use std::mem;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tool_core::mutex::lock;
use tool_core::speech::{RecognitionError, Transcript};

use super::process::EngineProcess;
use crate::protocol::Request;

type Reply = Result<Transcript, RecognitionError>;

enum Phase {
    /// The first start or a later one. The process is there as soon as it has been started.
    Starting(Option<Arc<EngineProcess>>),
    /// The process takes a phrase whenever nobody waits for an answer.
    Running {
        process: Arc<EngineProcess>,
        caller: Option<Sender<Reply>>,
    },
    GaveUp(String),
    Stopped,
}

/// Somebody has stopped the connection. Nothing will change this.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Stopped;

/// The way to the recognition process, whichever it is at the moment.
pub(super) struct Connection {
    phase: Mutex<Phase>,
    changed: Condvar,
}

impl Connection {
    pub(super) fn new() -> Self {
        Self { phase: Mutex::new(Phase::Starting(None)), changed: Condvar::new() }
    }

    /// Waits until the process is free, and then for its answer.
    pub(super) fn transcribe(&self, samples: &[f32], languages: Vec<String>) -> Reply {
        let (sender, answer) = mpsc::channel();
        let process = self.take_turn(sender)?;
        let request = Request { samples: samples.len(), languages };
        if process.send(&request, samples).is_err() {
            // It cannot answer half a request. The supervising thread notices the end and tells us why.
            process.kill();
        }
        answer.recv().unwrap_or_else(|_| Err(stopped()))
    }

    fn take_turn(&self, sender: Sender<Reply>) -> Result<Arc<EngineProcess>, RecognitionError> {
        let is_occupied =
            |phase: &mut Phase| matches!(phase, Phase::Starting(_) | Phase::Running { caller: Some(_), .. });
        let phase = self.changed.wait_while(self.lock(), is_occupied);
        match &mut *phase.unwrap_or_else(PoisonError::into_inner) {
            Phase::Running { process, caller } => {
                *caller = Some(sender);
                Ok(Arc::clone(process))
            }
            Phase::GaveUp(reason) => Err(RecognitionError(reason.clone())),
            Phase::Starting(_) | Phase::Stopped => Err(stopped()),
        }
    }

    /// Takes over a process that is not ready yet, so that a stop can end it.
    pub(super) fn begin(&self, process: &Arc<EngineProcess>) -> Result<(), Stopped> {
        self.enter(Phase::Starting(Some(Arc::clone(process)))).map(drop)
    }

    /// From now on the process gets the phrases.
    pub(super) fn open(&self, process: &Arc<EngineProcess>) -> Result<(), Stopped> {
        self.enter(Phase::Running { process: Arc::clone(process), caller: None }).map(drop)
    }

    /// Hands the answer to the one who waits for it. `false` when nobody does.
    pub(super) fn answer(&self, answer: Reply) -> bool {
        let caller = match &mut *self.lock() {
            Phase::Running { caller, .. } => caller.take(),
            _ => None,
        };
        self.changed.notify_all();
        // A caller waits for its answer whatever happens, so the message always arrives.
        caller.is_some_and(|caller| caller.send(answer).is_ok())
    }

    /// The process is lost. The present phrase fails, later ones wait for another process.
    pub(super) fn close(&self, reason: &str) -> Result<(), Stopped> {
        if let Phase::Running { caller: Some(caller), .. } = self.enter(Phase::Starting(None))? {
            // See `answer`.
            let _ = caller.send(Err(RecognitionError(reason.to_owned())));
        }
        Ok(())
    }

    /// There will be no other process. The first reason counts.
    pub(super) fn give_up(&self, reason: String) {
        let has_given_up = matches!(*self.lock(), Phase::GaveUp(_));
        if !has_given_up {
            // After a stop there is nothing to give up any more.
            let _ = self.enter(Phase::GaveUp(reason));
        }
    }

    /// Lets time pass, but not after a stop.
    pub(super) fn pause(&self, duration: Duration) -> Result<(), Stopped> {
        let is_waiting = |phase: &mut Phase| !matches!(phase, Phase::Stopped);
        let result = self.changed.wait_timeout_while(self.lock(), duration, is_waiting);
        let (_phase, timeout) = result.unwrap_or_else(PoisonError::into_inner);
        if timeout.timed_out() { Ok(()) } else { Err(Stopped) }
    }

    pub(super) fn is_stopped(&self) -> bool {
        matches!(*self.lock(), Phase::Stopped)
    }

    /// Ends the process and everything that waits for it. Takes up to a second.
    pub(super) fn stop(&self) {
        /// Together with the time to end it by force this stays below a second.
        const PATIENCE: Duration = Duration::from_millis(600);
        match self.enter(Phase::Stopped) {
            Ok(Phase::Running { process, caller: None }) => process.finish(PATIENCE),
            Ok(Phase::Running { process, caller: Some(_) } | Phase::Starting(Some(process))) => {
                process.kill();
            }
            Ok(Phase::Starting(None) | Phase::GaveUp(_) | Phase::Stopped) | Err(Stopped) => {}
        }
    }

    /// Returns the phase before.
    fn enter(&self, next: Phase) -> Result<Phase, Stopped> {
        let mut phase = self.lock();
        if matches!(*phase, Phase::Stopped) {
            return Err(Stopped);
        }
        let before = mem::replace(&mut *phase, next);
        drop(phase);
        self.changed.notify_all();
        Ok(before)
    }

    fn lock(&self) -> MutexGuard<'_, Phase> {
        // Under the lock the phase is only exchanged as a whole, so it is valid even after a panic.
        lock(&self.phase)
    }
}

fn stopped() -> RecognitionError {
    RecognitionError("the speech recognition has been stopped".to_owned())
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn a_stop_ends_the_pause_and_every_waiting_phrase() {
        let connection = Connection::new();
        thread::scope(|scope| {
            let pause = scope.spawn(|| connection.pause(Duration::from_secs(3600)));
            let phrase = scope.spawn(|| connection.transcribe(&[], Vec::new()));
            connection.stop();
            assert_eq!(pause.join().unwrap(), Err(Stopped));
            assert_eq!(phrase.join().unwrap(), Err(stopped()));
        });
        assert_eq!(connection.pause(Duration::ZERO), Err(Stopped));
    }

    #[test]
    fn the_first_reason_to_give_up_is_told_to_every_phrase() {
        let connection = Connection::new();
        connection.give_up("out of memory".into());
        connection.give_up("the thread has ended".into());
        for _ in 0..2 {
            let answer = connection.transcribe(&[], Vec::new());
            assert_eq!(answer, Err(RecognitionError("out of memory".into())));
        }
    }

    #[test]
    fn an_answer_needs_a_question() {
        let connection = Connection::new();
        assert!(!connection.answer(Ok(Transcript::default())));
    }
}
