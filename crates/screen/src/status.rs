//! What is going on. This decides what a key does now, and what the end of the program has to wait for.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tool_core::mutex::lock;
use tool_core::screen::{ScreenActivity, ScreenCommand};
use tool_core::stop_switch::StopSwitch;

use crate::orders::Order;
use crate::shot::ShotMode;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    /// From the key press until the picker is closed.
    Picking,
    Recording,
    /// A key has ended the recording. The next key works as if that had already happened.
    Finishing,
}

#[derive(Default)]
struct State {
    phase: Phase,
    recording: bool,
    exports: usize,
    editors: usize,
    stopping: bool,
    worker_ended: bool,
}

#[derive(Default)]
pub(crate) struct Status {
    state: Mutex<State>,
    changed: Condvar,
    abandoned: StopSwitch,
}

impl Status {
    /// Decides what a key does now, and gives the order for it.
    ///
    /// That happens in one step, so the orders arrive in the sequence of the decisions.
    pub(crate) fn press(&self, command: ScreenCommand, give: impl FnOnce(Order)) {
        let screenshot = match command {
            ScreenCommand::ToggleVideo => None,
            ScreenCommand::TakeScreenshot => Some(ShotMode::Plain),
            ScreenCommand::EditScreenshot => Some(ShotMode::Edit),
        };
        let mut state = self.lock();
        if state.stopping {
            return;
        }
        let (phase, order) = match (state.phase, screenshot) {
            // The picker has the keyboard. A key for something else is a slip.
            (Phase::Picking, _) => return,
            (Phase::Recording, Some(mode)) => (Phase::Recording, Order::RefuseScreenshot(mode)),
            (Phase::Recording, None) => (Phase::Finishing, Order::FinishRecording),
            (Phase::Idle | Phase::Finishing, Some(mode)) => (Phase::Picking, Order::TakeScreenshot(mode)),
            (Phase::Idle | Phase::Finishing, None) => (Phase::Picking, Order::StartRecording),
        };
        state.phase = phase;
        give(order);
    }

    pub(crate) fn activity(&self) -> ScreenActivity {
        let state = self.lock();
        ScreenActivity {
            picking: state.phase == Phase::Picking,
            recording: state.recording,
            exporting: state.exports > 0,
            open_editors: state.editors,
        }
    }

    /// A picker is open, or was open until just now.
    pub(crate) fn picking(self: &Arc<Self>) -> Mark {
        self.mark(
            |state| state.phase = Phase::Picking,
            |state| {
                if state.phase == Phase::Picking {
                    state.phase = Phase::Idle;
                }
            },
        )
    }

    pub(crate) fn recording(self: &Arc<Self>) -> Mark {
        self.mark(
            |state| {
                state.phase = Phase::Recording;
                state.recording = true;
            },
            |state| {
                state.recording = false;
                // The next picker may already be ordered.
                if state.phase != Phase::Picking {
                    state.phase = Phase::Idle;
                }
            },
        )
    }

    /// The recording is about to end, although no key has ended it.
    pub(crate) fn finish_recording(&self) {
        self.change(|state| {
            if state.phase == Phase::Recording {
                state.phase = Phase::Finishing;
            }
        });
    }

    pub(crate) fn exporting(self: &Arc<Self>) -> Mark {
        self.mark(|state| state.exports += 1, |state| state.exports -= 1)
    }

    pub(crate) fn editing(self: &Arc<Self>) -> Mark {
        self.mark(|state| state.editors += 1, |state| state.editors -= 1)
    }

    pub(crate) fn working(self: &Arc<Self>) -> Mark {
        self.mark(|_| {}, |state| state.worker_ended = true)
    }

    fn mark(self: &Arc<Self>, begin: fn(&mut State), end: fn(&mut State)) -> Mark {
        self.change(begin);
        Mark { status: Arc::clone(self), end }
    }

    /// From now on no key has an effect.
    pub(crate) fn begin_stop(&self) {
        self.change(|state| state.stopping = true);
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.lock().stopping
    }

    /// Recordings that are not completely saved are given up.
    pub(crate) fn abandon_recordings(&self) {
        self.abandoned.stop();
        // Whoever waits for the exports has to look at the switch.
        self.change(|_| {});
    }

    /// Is stopped by [`Self::abandon_recordings`].
    pub(crate) const fn abandoned(&self) -> &StopSwitch {
        &self.abandoned
    }

    /// Whether a recording is running or being finished, and nobody has given it up.
    pub(crate) fn has_wanted_recording(&self) -> bool {
        self.lock().recording && !self.abandoned.is_stopped()
    }

    /// Returns whether the worker has ended in time.
    pub(crate) fn wait_for_worker(&self, deadline: Instant) -> bool {
        self.wait(Some(deadline), |state| state.worker_ended)
    }

    /// Returns whether all editors have been closed in time.
    pub(crate) fn wait_for_editors(&self, deadline: Instant) -> bool {
        self.wait(Some(deadline), |state| state.editors == 0)
    }

    /// Returns whether all exports have ended in time.
    pub(crate) fn wait_for_exports(&self, deadline: Instant) -> bool {
        self.wait(Some(deadline), |state| state.exports == 0)
    }

    /// Takes as long as the exports take, unless somebody gives them up.
    pub(crate) fn wait_for_exports_or_abandon(&self) {
        self.wait(None, |state| state.exports == 0 || self.abandoned.is_stopped());
    }

    fn wait(&self, deadline: Option<Instant>, done: impl Fn(&State) -> bool) -> bool {
        let mut state = self.lock();
        while !done(&state) {
            let Some(deadline) = deadline else {
                state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let waited = self.changed.wait_timeout(state, left);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Changes only assign plain values, so a panic cannot leave the state half changed.
        lock(&self.state)
    }
}

/// Something lasts until this value is dropped, even when its thread panics.
#[must_use]
pub(crate) struct Mark {
    status: Arc<Status>,
    end: fn(&mut State),
}

impl Drop for Mark {
    fn drop(&mut self) {
        self.status.change(self.end);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    const VIDEO: ScreenCommand = ScreenCommand::ToggleVideo;
    const PLAIN: ScreenCommand = ScreenCommand::TakeScreenshot;
    const EDIT: ScreenCommand = ScreenCommand::EditScreenshot;
    /// For everything that happens at once unless something is wrong.
    const LIMIT: Duration = Duration::from_secs(60);

    fn press(status: &Status, command: ScreenCommand) -> Option<Order> {
        let mut given = None;
        status.press(command, |order| given = Some(order));
        given
    }

    #[test]
    fn keys_do_nothing_until_the_picker_is_closed() {
        let status = Arc::new(Status::default());
        assert_eq!(press(&status, PLAIN), Some(Order::TakeScreenshot(ShotMode::Plain)));
        assert!(status.activity().picking);
        for command in [PLAIN, EDIT, VIDEO] {
            assert_eq!(press(&status, command), None);
        }
        drop(status.picking());
        assert!(!status.activity().picking);
        assert_eq!(press(&status, EDIT), Some(Order::TakeScreenshot(ShotMode::Edit)));
    }

    #[test]
    fn only_the_video_key_works_during_a_recording() {
        let status = Arc::new(Status::default());
        assert_eq!(press(&status, VIDEO), Some(Order::StartRecording));
        let picking = status.picking();
        let recording = status.recording();
        drop(picking);
        assert_eq!(press(&status, PLAIN), Some(Order::RefuseScreenshot(ShotMode::Plain)));
        assert_eq!(press(&status, EDIT), Some(Order::RefuseScreenshot(ShotMode::Edit)));
        assert_eq!(press(&status, VIDEO), Some(Order::FinishRecording));
        // The worker has not ended the recording yet, but this key already means the next one.
        assert_eq!(press(&status, VIDEO), Some(Order::StartRecording));
        assert!(status.activity().recording);
        drop(recording);
        assert!(!status.activity().recording);
        assert!(status.activity().picking);
    }

    #[test]
    fn a_recording_that_ends_by_itself_does_not_block_screenshots() {
        let status = Arc::new(Status::default());
        let recording = status.recording();
        status.finish_recording();
        assert_eq!(press(&status, PLAIN), Some(Order::TakeScreenshot(ShotMode::Plain)));
        drop(recording);
        assert!(status.activity().picking);
    }

    #[test]
    fn keys_do_nothing_after_the_stop() {
        let status = Status::default();
        status.begin_stop();
        for command in [PLAIN, EDIT, VIDEO] {
            assert_eq!(press(&status, command), None);
        }
    }

    #[test]
    fn exports_and_editors_are_counted() {
        let status = Arc::new(Status::default());
        let marks = [status.exporting(), status.editing(), status.editing()];
        let busy = status.activity();
        assert!(busy.exporting);
        assert_eq!(busy.open_editors, 2);
        assert!(!status.wait_for_editors(Instant::now()));
        assert!(!status.wait_for_exports(Instant::now()));
        drop(marks);
        assert_eq!(status.activity(), ScreenActivity::default());
        assert!(status.wait_for_editors(Instant::now()));
        assert!(status.wait_for_exports(Instant::now()));
    }

    #[test]
    fn nobody_waits_for_exports_that_are_given_up() {
        let status = Arc::new(Status::default());
        let _export = status.exporting();
        status.abandon_recordings();
        let (report, ended) = mpsc::channel();
        let waiting = Arc::clone(&status);
        thread::spawn(move || {
            waiting.wait_for_exports_or_abandon();
            report.send(()).unwrap();
        });
        assert_eq!(ended.recv_timeout(LIMIT), Ok(()));
    }

    #[test]
    fn giving_up_recordings_wakes_whoever_waits() {
        let status = Status::default();
        let (report, has_looked) = mpsc::channel();
        thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                let started = Instant::now();
                status.wait(Some(started + LIMIT), |_| {
                    let is_given_up = status.abandoned().is_stopped();
                    // Under the lock: the change that follows finds a thread that sleeps, and has to wake it.
                    report.send(()).unwrap();
                    is_given_up
                });
                started.elapsed()
            });
            has_looked.recv_timeout(LIMIT).unwrap();
            status.abandon_recordings();
            // A wait that nobody ends may be over a moment before its time.
            assert!(waiting.join().unwrap() < LIMIT / 2, "nobody has woken it");
        });
    }

    #[test]
    fn a_recording_is_wanted_until_it_is_given_up() {
        let status = Arc::new(Status::default());
        assert!(!status.has_wanted_recording());
        let recording = status.recording();
        assert!(status.has_wanted_recording());
        status.abandon_recordings();
        assert!(!status.has_wanted_recording());
        assert!(status.activity().recording);
        drop(recording);
        assert!(!status.activity().recording);
    }
}
