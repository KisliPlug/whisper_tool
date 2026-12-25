//! Threads and time. Tests carry out the jobs themselves and move the clock by hand.

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use tool_core::activity_log::ActivityLog;
use tool_core::mutex::lock;
use tool_os::error_text;

use crate::dictation::Stopwatch;

pub type Job = Box<dyn FnOnce() + Send>;

/// A job that is done again and again until it answers with `Break`.
pub type RepeatedJob = Box<dyn FnMut() -> ControlFlow<()> + Send>;

/// Every job gets a thread of its own. If the thread cannot be created, the job is dropped.
pub trait Scheduler: Stopwatch {
    fn spawn(&self, name: &str, job: Job);

    /// Begins when the delay is over.
    fn after(&self, delay: Duration, name: &str, job: Job);

    /// Begins at once and waits between two rounds.
    fn repeat(&self, pause: Duration, name: &str, job: RepeatedJob);
}

/// Real threads and real time.
pub struct SystemScheduler {
    started: Instant,
    log: Arc<dyn ActivityLog>,
}

impl SystemScheduler {
    pub fn new(log: Arc<dyn ActivityLog>) -> Self {
        Self { started: Instant::now(), log }
    }
}

impl Stopwatch for SystemScheduler {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Scheduler for SystemScheduler {
    fn spawn(&self, name: &str, job: Job) {
        if let Err(error) = thread::Builder::new().name(name.to_owned()).spawn(job) {
            self.log.error(&format!("THREAD_ERROR | {name} cannot start: {}", error_text(&error)));
        }
    }

    fn after(&self, delay: Duration, name: &str, job: Job) {
        let wait_first = move || {
            thread::sleep(delay);
            job();
        };
        self.spawn(name, Box::new(wait_first));
    }

    fn repeat(&self, pause: Duration, name: &str, mut job: RepeatedJob) {
        // The panic hook has reported a panic. One bad round is no reason to give up.
        let mut round = move || catch_unwind(AssertUnwindSafe(&mut job)).unwrap_or(ControlFlow::Continue(()));
        let rounds = move || {
            while round().is_continue() {
                thread::sleep(pause);
            }
        };
        self.spawn(name, Box::new(rounds));
    }
}

/// Jobs that must not overlap or overtake each other. A thread exists only while there is work.
pub(super) struct JobQueue {
    name: &'static str,
    scheduler: Arc<dyn Scheduler>,
    waiting: Arc<Mutex<Waiting>>,
}

#[derive(Default)]
struct Waiting {
    jobs: VecDeque<Job>,
    /// Alive as long as a thread takes care of the jobs. Dies also when that thread could not be created, so
    /// that the next job gets another one.
    worker: Weak<Worker>,
}

struct Worker;

impl JobQueue {
    pub(super) fn new(name: &'static str, scheduler: Arc<dyn Scheduler>) -> Self {
        Self { name, scheduler, waiting: Arc::default() }
    }

    pub(super) fn push(&self, job: impl FnOnce() + Send + 'static) {
        let mut waiting = lock(&self.waiting);
        waiting.jobs.push_back(Box::new(job));
        if waiting.worker.strong_count() > 0 {
            return;
        }
        let worker = Arc::new(Worker);
        waiting.worker = Arc::downgrade(&worker);
        drop(waiting);
        let waiting = Arc::clone(&self.waiting);
        let work = move || {
            let _worker = worker;
            work_off(&waiting);
        };
        self.scheduler.spawn(self.name, Box::new(work));
    }
}

fn work_off(waiting: &Mutex<Waiting>) {
    while let Some(job) = next_job(waiting) {
        // The panic hook has reported a panic. The other jobs have nothing to do with it.
        let _ = catch_unwind(AssertUnwindSafe(job));
    }
}

fn next_job(waiting: &Mutex<Waiting>) -> Option<Job> {
    let mut waiting = lock(waiting);
    let job = waiting.jobs.pop_front();
    if job.is_none() {
        // Decided under the same lock, so that a job which arrives now starts a new thread.
        waiting.worker = Weak::new();
    }
    job
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    use tool_core::activity_log::Severity;

    use super::*;

    /// Only ends a test that would hang otherwise.
    const PATIENCE: Duration = Duration::from_secs(60);

    struct NoLog;

    impl ActivityLog for NoLog {
        fn write(&self, _: Severity, _: &str) {}
    }

    fn scheduler() -> Arc<SystemScheduler> {
        Arc::new(SystemScheduler::new(Arc::new(NoLog)))
    }

    #[test]
    fn a_job_runs_on_a_thread_with_its_name() {
        let (sender, names) = mpsc::channel();
        let job = move || sender.send(thread::current().name().map(str::to_owned)).unwrap();
        scheduler().spawn("audio-start", Box::new(job));
        assert_eq!(names.recv_timeout(PATIENCE).unwrap().as_deref(), Some("audio-start"));
    }

    #[test]
    fn a_delayed_job_does_not_begin_too_early() {
        let scheduler = scheduler();
        let (sender, times) = mpsc::channel();
        let clock = Arc::clone(&scheduler);
        let begin = scheduler.elapsed();
        let delay = Duration::from_millis(30);
        scheduler.after(delay, "limit", Box::new(move || sender.send(clock.elapsed()).unwrap()));
        assert!(times.recv_timeout(PATIENCE).unwrap() >= begin + delay);
    }

    #[test]
    fn a_repeated_job_survives_a_panic_and_ends_when_it_wants() {
        let (sender, rounds) = mpsc::channel();
        let mut round = 0;
        let job = move || {
            round += 1;
            sender.send(round).unwrap();
            assert_ne!(round, 2, "this round fails on purpose");
            if round == 3 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        scheduler().repeat(Duration::ZERO, "watcher", Box::new(job));
        assert_eq!(rounds.iter().collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn queued_jobs_run_in_order_and_one_at_a_time() {
        let queue = JobQueue::new("microphone", scheduler());
        let (sender, results) = mpsc::channel();
        let is_busy = Arc::new(AtomicBool::new(false));
        for number in 0..50 {
            let (sender, is_busy) = (sender.clone(), Arc::clone(&is_busy));
            queue.push(move || {
                let is_alone = !is_busy.swap(true, Ordering::SeqCst);
                thread::yield_now();
                is_busy.store(false, Ordering::SeqCst);
                sender.send((number, is_alone)).unwrap();
                assert_ne!(number, 7, "this job fails on purpose");
            });
        }
        drop(sender);
        let expected: Vec<_> = (0..50).map(|number| (number, true)).collect();
        assert_eq!(results.iter().collect::<Vec<_>>(), expected);
    }
}
