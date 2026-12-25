//! Time that stands still until the test moves it, and threads that run one after the other.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use whisper_tool::dictation::Stopwatch;
use whisper_tool::runtime::{Job, RepeatedJob, Scheduler};

use crate::runtime::trace::Trace;

/// Keeps every job until the test lets it run, on the thread of the test.
pub(crate) struct ManualScheduler {
    trace: Arc<Trace>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    now: Duration,
    planned: Vec<Planned>,
    last_number: u64,
    /// The names of threads that do not get any further.
    held_names: HashSet<String>,
}

struct Planned {
    due: Duration,
    /// Jobs that are due at the same moment run in the order in which they were planned.
    number: u64,
    name: String,
    is_held: bool,
    work: Work,
}

enum Work {
    Once(Job),
    Repeated { pause: Duration, job: RepeatedJob },
}

impl ManualScheduler {
    pub(crate) fn new(trace: Arc<Trace>) -> Self {
        Self { trace, state: Mutex::default() }
    }

    /// Runs the job that is due next, but none that is due after `end`. The clock follows it.
    ///
    /// Returns whether there was one.
    pub(crate) fn run_next(&self, end: Duration) -> bool {
        let Some(Planned { name, work, .. }) = self.take_next(end) else { return false };
        match work {
            Work::Once(job) => {
                self.watch(&name, job);
            }
            Work::Repeated { pause, mut job } => {
                let result = self.watch(&name, &mut job);
                if result.is_none_or(|flow| flow.is_continue()) {
                    self.plan(pause, &name, Work::Repeated { pause, job });
                }
            }
        }
        true
    }

    fn take_next(&self, end: Duration) -> Option<Planned> {
        let mut state = self.state();
        let end = end.max(state.now);
        let ready = state.planned.iter().enumerate().filter(|(_, job)| !job.is_held && job.due <= end);
        let (index, _) = ready.min_by_key(|(_, job)| (job.due, job.number))?;
        let job = state.planned.swap_remove(index);
        state.now = state.now.max(job.due);
        Some(job)
    }

    /// A panic ends only the job that it happens in.
    fn watch<T>(&self, name: &str, job: impl FnOnce() -> T) -> Option<T> {
        let result = catch_unwind(AssertUnwindSafe(job));
        if result.is_err() {
            self.trace.add(format!("panic in {name}"));
        }
        result.ok()
    }

    fn plan(&self, delay: Duration, name: &str, work: Work) {
        let mut state = self.state();
        state.last_number += 1;
        let job = Planned {
            due: state.now + delay,
            number: state.last_number,
            name: name.to_owned(),
            is_held: state.held_names.contains(name),
            work,
        };
        state.planned.push(job);
    }

    /// The job that runs takes so long.
    pub(crate) fn spend(&self, duration: Duration) {
        self.state().now += duration;
    }

    /// Nothing happens until then. The clock never goes back.
    pub(crate) fn wait_until(&self, moment: Duration) {
        let mut state = self.state();
        state.now = state.now.max(moment);
    }

    /// Threads with this name that begin after this call hang.
    pub(crate) fn hold(&self, name: &str) {
        self.state().held_names.insert(name.to_owned());
    }

    /// The threads that hang under this name go on. Those that begin later hang as before.
    pub(crate) fn release(&self, name: &str) {
        for job in self.state().planned.iter_mut().filter(|job| job.name == name) {
            job.is_held = false;
        }
    }

    /// As if the system could not create the threads that hang under this name.
    pub(crate) fn lose(&self, name: &str) {
        let is_lost = |job: &mut Planned| job.is_held && job.name == name;
        let lost: Vec<_> = self.state().planned.extract_if(.., is_lost).collect();
        // The lock is free again: the jobs may have something to say when they are dropped.
        drop(lost);
    }

    /// The next round of a repeated job begins now.
    pub(crate) fn hurry(&self, name: &str) {
        let mut state = self.state();
        let now = state.now;
        for job in state.planned.iter_mut().filter(|job| job.name == name) {
            job.due = now;
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl Stopwatch for ManualScheduler {
    fn elapsed(&self) -> Duration {
        self.state().now
    }
}

impl Scheduler for ManualScheduler {
    fn spawn(&self, name: &str, job: Job) {
        self.plan(Duration::ZERO, name, Work::Once(job));
    }

    fn after(&self, delay: Duration, name: &str, job: Job) {
        self.plan(delay, name, Work::Once(job));
    }

    fn repeat(&self, pause: Duration, name: &str, job: RepeatedJob) {
        self.plan(Duration::ZERO, name, Work::Repeated { pause, job });
    }
}
