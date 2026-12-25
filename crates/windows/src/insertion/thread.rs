//! The thread on which all texts are inserted.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tool_core::config::InsertMode;
use tool_core::insertion::{InsertOutcome, TextOutput, WindowId};
use tool_core::mutex::lock;
use tool_os::error_text;
use tool_os::worker::Worker;

use super::Context;
use super::delivery::Delivery;
use super::target_window;
use crate::system_calls::SystemCalls;

const STOP_LIMIT: Duration = Duration::from_secs(1);
/// Longer than everything that happens before the first key takes at worst: copying, asking two windows for an
/// answer and waiting until the right one is in front. Only a call that hangs takes longer.
const KEYS_LIMIT: Duration = Duration::from_secs(5);
const ENDED: &str = "text insertion has ended";

/// What the thread does with a text.
pub(super) type Insert = Box<dyn FnMut(&Delivery) -> InsertOutcome + Send>;

struct Job {
    delivery: Arc<Delivery>,
    answer: Sender<InsertOutcome>,
}

/// Inserts one text after another.
///
/// The thread moves from desktop to desktop, and Windows forbids that to a thread with windows or hooks.
/// It cannot watch the hotkeys either: on a desktop that is opened for sending keys, none are seen.
pub(super) struct InsertionThread {
    context: Context,
    new_insert: Box<dyn Fn(Context) -> Insert + Send + Sync>,
    /// `None` until the first text comes, after a text that has hung, and after the stop.
    worker: Mutex<Option<Worker<Job>>>,
    keys_limit: Duration,
    stop_limit: Duration,
}

impl InsertionThread {
    /// `new_insert` makes the work of a thread. One that hangs is replaced.
    pub(super) fn new(
        context: Context,
        new_insert: impl Fn(Context) -> Insert + Send + Sync + 'static,
    ) -> Self {
        Self {
            context,
            new_insert: Box::new(new_insert),
            worker: Mutex::new(None),
            keys_limit: KEYS_LIMIT,
            stop_limit: STOP_LIMIT,
        }
    }

    fn hand_over(&self, job: Job) -> Result<(), String> {
        let mut place = lock(&self.worker);
        if self.context.stopping.is_stopped() {
            return Err(ENDED.to_owned());
        }
        let worker = match &mut *place {
            Some(worker) => worker,
            empty => empty.insert(self.start_worker()?),
        };
        if worker.hand_over(job) { Ok(()) } else { Err(ENDED.to_owned()) }
    }

    fn start_worker(&self) -> Result<Worker<Job>, String> {
        let mut insert = (self.new_insert)(self.context.clone());
        let work = move |job: Job| {
            let outcome = insert(&job.delivery);
            // Fails only when the caller has given up, and then nobody wants to know.
            let _ = job.answer.send(outcome);
        };
        Worker::start("text insertion", self.stop_limit, work)
            .map_err(|error| format!("text insertion cannot start: {}", error_text(&error)))
    }

    /// Waits with a limit until the keys are pressed, and then until all of them are.
    fn outcome(&self, delivery: &Delivery, answers: &Receiver<InsertOutcome>) -> InsertOutcome {
        let mut answer = answers.recv_timeout(self.keys_limit);
        if answer == Err(RecvTimeoutError::Timeout) {
            if let Some(outcome) = self.give_up(delivery) {
                return outcome;
            }
            answer = answers.recv().map_err(RecvTimeoutError::from);
        }
        // The panic hook has reported the reason.
        answer.unwrap_or_else(|_| InsertOutcome::Failed("text insertion has crashed".to_owned()))
    }

    fn give_up(&self, delivery: &Delivery) -> Option<InsertOutcome> {
        let outcome = delivery.give_up()?;
        let limit = self.keys_limit.as_secs_f64();
        self.context.log.warning(&format!("PASTE_WARN   | no answer for {limit:.1}s; text given up"));
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker {
            worker.abandon();
        }
        Some(outcome)
    }
}

impl TextOutput for InsertionThread {
    fn capture_target(&self) -> Option<WindowId> {
        target_window::capture(&SystemCalls, &*self.context.log)
    }

    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome {
        // A window that hangs must not keep the clipboard, so the reservation ends here and not on the thread.
        let needs_clipboard = self.context.mode == InsertMode::Clipboard;
        let _reservation = needs_clipboard.then(|| self.context.clipboard.reserve());
        let delivery = Arc::new(Delivery::new(text, target));
        let (answer, answers) = mpsc::channel();
        if let Err(reason) = self.hand_over(Job { delivery: Arc::clone(&delivery), answer }) {
            return InsertOutcome::Failed(reason);
        }
        self.outcome(&delivery, &answers)
    }

    fn stop(&self) {
        self.context.stopping.stop();
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker {
            worker.stop();
        }
    }
}

impl Drop for InsertionThread {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use serde_json::json;
    use tool_core::clipboard::Clipboard;
    use tool_core::insertion::NotSent;

    use super::*;
    use crate::insertion::recorded_windows::recorded_context;
    use crate::recorded_system::RecordedSystem;

    const PLENTY_OF_TIME: Duration = Duration::from_secs(60);
    const ONLY_COPIED: InsertOutcome = InsertOutcome::CopiedOnly(NotSent::TargetLost);

    /// Every thread that is started does the same.
    fn output(insert: impl Fn(&Delivery) -> InsertOutcome + Send + Sync + 'static) -> InsertionThread {
        let context = recorded_context(&RecordedSystem::new(&json!({})), InsertMode::Clipboard);
        let insert = Arc::new(insert);
        InsertionThread::new(context, move |_| {
            let insert = Arc::clone(&insert);
            Box::new(move |delivery| insert(delivery))
        })
    }

    fn failed(reason: &str) -> InsertOutcome {
        InsertOutcome::Failed(reason.to_owned())
    }

    #[test]
    fn all_texts_go_to_one_thread() {
        let (report, reported) = mpsc::channel();
        let output = output(move |delivery| {
            report.send((thread::current().id(), delivery.target)).unwrap();
            InsertOutcome::Failed(delivery.text.to_uppercase())
        });
        assert_eq!(output.insert("a", Some(WindowId(7))), failed("A"));
        assert_eq!(output.insert("b", None), failed("B"));
        let (first, second) = (reported.recv().unwrap(), reported.recv().unwrap());
        assert_eq!((first.1, second.1), (Some(WindowId(7)), None));
        assert_eq!(first.0, second.0);
        assert_ne!(first.0, thread::current().id());
    }

    #[test]
    fn a_crash_concerns_only_one_text() {
        let output = output(|delivery| {
            assert_ne!(delivery.text, "bad", "wanted by this test");
            InsertOutcome::Sent
        });
        assert_eq!(output.insert("bad", None), failed("text insertion has crashed"));
        assert_eq!(output.insert("good", None), InsertOutcome::Sent);
    }

    #[test]
    fn a_window_that_hangs_costs_only_its_own_text() {
        let (answer, answered) = mpsc::channel::<Infallible>();
        let answered = Mutex::new(answered);
        let (report, late_keys) = mpsc::channel();
        let mut output = output(move |delivery| {
            delivery.note_copied();
            if delivery.text == "hangs" {
                lock(&answered).recv().unwrap_err();
                report.send(delivery.begin_keys()).unwrap();
            }
            InsertOutcome::Sent
        });
        // Even on a busy computer the thread gets as far as the copy in this time.
        output.keys_limit = Duration::from_secs(2);
        assert_eq!(output.insert("hangs", None), ONLY_COPIED);
        output.keys_limit = PLENTY_OF_TIME;
        assert_eq!(output.insert("next", None), InsertOutcome::Sent);
        drop(answer);
        assert_eq!(late_keys.recv(), Ok(false));
    }

    #[test]
    fn the_limit_does_not_concern_the_keys_themselves() {
        let mut output = output(|_| InsertOutcome::Sent);
        output.keys_limit = Duration::ZERO;
        let delivery = Delivery::new("a long text that is typed", None);
        assert!(delivery.begin_keys());
        let (answer, answers) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(20));
                answer.send(InsertOutcome::Sent).unwrap();
            });
            assert_eq!(output.outcome(&delivery, &answers), InsertOutcome::Sent);
        });
    }

    #[test]
    fn file_copy_waits_for_paste() {
        for (mode, has_to_wait) in [(InsertMode::Clipboard, true), (InsertMode::Typing, false)] {
            let system = RecordedSystem::new(&json!({}));
            let context = recorded_context(&system, mode);
            let clipboard = Arc::clone(&context.clipboard);
            let (report, has_begun) = mpsc::channel();
            let (release, released) = mpsc::channel::<Infallible>();
            let released = Arc::new(Mutex::new(released));
            let output = InsertionThread::new(context, move |_| {
                let (report, released) = (report.clone(), Arc::clone(&released));
                Box::new(move |_| {
                    report.send(()).unwrap();
                    lock(&released).recv().unwrap_err();
                    InsertOutcome::Sent
                })
            });
            thread::scope(|scope| {
                scope.spawn(|| output.insert("text", None));
                has_begun.recv().unwrap();
                let copying = scope.spawn(|| clipboard.set_files(&[PathBuf::from("C:/a.png")]));
                if has_to_wait {
                    thread::sleep(Duration::from_millis(100));
                    assert_eq!(system.trace.count("SetClipboardData"), 0);
                    drop(release);
                    copying.join().unwrap().unwrap();
                } else {
                    copying.join().unwrap().unwrap();
                    drop(release);
                }
            });
            assert_eq!(system.trace.count("SetClipboardData"), 1);
        }
    }

    #[test]
    fn the_stop_waits_for_the_text_in_progress() {
        let (report, has_begun) = mpsc::channel();
        let (release, stop_seen) = mpsc::channel::<Infallible>();
        let stop_seen = Mutex::new(stop_seen);
        let is_finished = Arc::new(AtomicBool::new(false));
        let mut output = output({
            let is_finished = Arc::clone(&is_finished);
            move |_| {
                report.send(()).unwrap();
                lock(&stop_seen).recv().unwrap_err();
                is_finished.store(true, Ordering::SeqCst);
                InsertOutcome::Sent
            }
        });
        output.stop_limit = PLENTY_OF_TIME;
        output.context.stopping.on_stop(move || drop(release));
        thread::scope(|scope| {
            let caller = scope.spawn(|| output.insert("in progress", None));
            has_begun.recv().unwrap();
            output.stop();
            assert!(is_finished.load(Ordering::SeqCst));
            assert_eq!(caller.join().unwrap(), InsertOutcome::Sent);
        });
        assert_eq!(output.insert("too late", None), failed(ENDED));
    }

    #[test]
    fn a_window_that_does_not_answer_cannot_prevent_the_stop() {
        let (report, has_begun) = mpsc::channel();
        let (answer, answered) = mpsc::channel::<Infallible>();
        let answered = Mutex::new(answered);
        let mut output = output(move |_| {
            report.send(()).unwrap();
            lock(&answered).recv().unwrap_err();
            InsertOutcome::Sent
        });
        output.stop_limit = Duration::ZERO;
        thread::scope(|scope| {
            scope.spawn(|| output.insert("hangs", None));
            has_begun.recv().unwrap();
            output.stop();
            drop(answer);
        });
    }
}
