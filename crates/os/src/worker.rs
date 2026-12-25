//! A thread that does jobs one after another, so that nobody has to wait for them.

use std::convert::Infallible;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use tool_core::mutex::lock;

/// Dropping it stops it.
pub struct Worker<Job> {
    /// `None` after the stop. Without a sender the thread ends when all jobs are done.
    jobs: Mutex<Option<Sender<Job>>>,
    /// Nothing is ever sent: it is closed when the thread ends. `None` when nobody has to wait any more.
    running: Mutex<Option<Receiver<Infallible>>>,
    patience: Duration,
}

impl<Job: Send + 'static> Worker<Job> {
    /// `patience` is the longest time that the stop may take.
    pub fn start(
        name: &str,
        patience: Duration,
        mut work: impl FnMut(Job) + Send + 'static,
    ) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel();
        let (alive, running) = mpsc::channel();
        thread::Builder::new().name(name.to_owned()).spawn(move || {
            for job in queue {
                // The panic hook of the program has reported it. The next job gets its chance.
                let _ = panic::catch_unwind(AssertUnwindSafe(|| work(job)));
            }
            drop(alive);
        })?;
        Ok(Self { jobs: Mutex::new(Some(jobs)), running: Mutex::new(Some(running)), patience })
    }
}

impl<Job> Worker<Job> {
    /// Returns whether the job will be done. After the stop it is dropped.
    pub fn hand_over(&self, job: Job) -> bool {
        // As long as there is a sender, the thread listens.
        lock(&self.jobs).as_ref().is_some_and(|jobs| jobs.send(job).is_ok())
    }

    /// Waits for the jobs that are left, but not longer than allowed.
    pub fn stop(&self) {
        drop(lock(&self.jobs).take());
        let running = lock(&self.running).take();
        if let Some(running) = running {
            // Either the thread has ended, or it goes on alone for as long as the program lives.
            let _ = running.recv_timeout(self.patience);
        }
    }

    /// Leaves the thread to itself, because its job hangs. If it ever goes on, it ends after the jobs that are
    /// left.
    pub fn abandon(self) {
        drop(lock(&self.running).take());
    }
}

impl<Job> Drop for Worker<Job> {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn dropping_waits_for_the_jobs_that_are_left() {
        let done = Arc::new(Mutex::new(Vec::new()));
        let worker = Worker::start("test", LONG, {
            let done = Arc::clone(&done);
            move |number| {
                thread::sleep(Duration::from_millis(20));
                done.lock().unwrap().push(number);
            }
        });
        let worker = worker.unwrap();
        assert!((1..=3).all(|number| worker.hand_over(number)));
        drop(worker);
        assert_eq!(*done.lock().unwrap(), [1, 2, 3]);
    }

    #[test]
    fn nothing_is_accepted_after_the_stop() {
        let (sender, results) = mpsc::channel();
        let worker = Worker::start("test", LONG, move |number: i32| sender.send(number).unwrap());
        let worker = worker.unwrap();
        assert!(worker.hand_over(1));
        worker.stop();
        assert!(!worker.hand_over(2));
        assert_eq!(results.iter().collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn dropping_does_not_wait_longer_than_allowed() {
        let (release, gate) = mpsc::channel::<()>();
        let worker = Worker::start("test", Duration::ZERO, move |()| {
            let _ = gate.recv();
        });
        let worker = worker.unwrap();
        worker.hand_over(());
        // The job is stuck until `release` is gone, which happens only after this returns.
        drop(worker);
        drop(release);
    }

    #[test]
    fn nobody_waits_for_an_abandoned_thread() {
        let (release, gate) = mpsc::channel::<()>();
        let worker = Worker::start("test", LONG, move |()| {
            let _ = gate.recv();
        });
        let worker = worker.unwrap();
        worker.hand_over(());
        // The job is stuck until `release` is gone, which happens only after this returns.
        worker.abandon();
        drop(release);
    }

    #[test]
    fn a_panic_ends_only_its_own_job() {
        let (sender, results) = mpsc::channel();
        let worker = Worker::start("test", LONG, move |number: i32| {
            assert_ne!(number, 1, "expected in this test");
            sender.send(number).unwrap();
        });
        let worker = worker.unwrap();
        worker.hand_over(1);
        worker.hand_over(2);
        assert_eq!(results.recv(), Ok(2));
    }
}
