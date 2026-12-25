//! Ending something that blocks another thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::mutex::lock;

type Action = Box<dyn FnOnce() + Send>;

/// Shared by the one who waits and the one who wants to end the waiting. It cannot be switched back.
#[derive(Clone, Default)]
pub struct StopSwitch {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    stopped: Condvar,
}

#[derive(Default)]
struct State {
    stopped: bool,
    actions: Vec<Action>,
}

impl StopSwitch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs the registered actions, each of them once.
    pub fn stop(&self) {
        let actions = {
            let mut state = self.state();
            state.stopped = true;
            std::mem::take(&mut state.actions)
        };
        self.shared.stopped.notify_all();
        for action in actions {
            action();
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.state().stopped
    }

    /// Waits for the stop, but not longer than this. Tells whether it has happened.
    pub fn wait(&self, limit: Duration) -> bool {
        let result = self.shared.stopped.wait_timeout_while(self.state(), limit, |state| !state.stopped);
        result.unwrap_or_else(PoisonError::into_inner).0.stopped
    }

    /// Runs the action at the stop, or at once when that has already happened.
    pub fn on_stop(&self, action: impl FnOnce() + Send + 'static) {
        let mut state = self.state();
        if state.stopped {
            drop(state);
            action();
        } else {
            state.actions.push(Box::new(action));
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // No action runs under the lock, so a panic cannot leave the state half changed.
        lock(&self.shared.state)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;
    use std::time::Instant;

    use super::*;

    fn counter() -> (Arc<AtomicU32>, impl FnOnce() + Send + 'static) {
        let count = Arc::new(AtomicU32::new(0));
        let shared = Arc::clone(&count);
        (count, move || {
            shared.fetch_add(1, Ordering::SeqCst);
        })
    }

    #[test]
    fn an_action_runs_once_at_the_stop() {
        let switch = StopSwitch::new();
        let (count, action) = counter();
        switch.on_stop(action);
        assert_eq!(count.load(Ordering::SeqCst), 0);
        switch.clone().stop();
        switch.stop();
        assert!(switch.is_stopped());
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_action_that_comes_too_late_runs_at_once() {
        let switch = StopSwitch::new();
        switch.stop();
        let (count, action) = counter();
        switch.on_stop(action);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_wait_ends_with_the_stop() {
        const LONG: Duration = Duration::from_secs(60);
        let switch = StopSwitch::new();
        assert!(!switch.wait(Duration::ZERO));
        let started = Instant::now();
        thread::scope(|scope| {
            let waiting = scope.spawn(|| switch.wait(LONG));
            switch.stop();
            assert!(waiting.join().unwrap());
        });
        assert!(switch.wait(LONG));
        assert!(started.elapsed() < LONG);
    }

    #[test]
    fn an_action_may_use_the_switch() {
        let switch = StopSwitch::new();
        let inner = switch.clone();
        let (count, action) = counter();
        switch.on_stop(move || inner.on_stop(action));
        switch.stop();
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
