//! The end of the program: everything that runs is ended, and nothing can hold the end up.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;
use std::{io, mem};

use tool_core::notification::USUAL_LIFETIME;
use tool_core::screen::ExportsAtExit;
use tool_core::tray::{BalloonKind, TrayStatus};
use tool_os::error_text;

use super::Context;
use super::message::{Answer, Message, tell};
use super::services::{Service, Services, Step};
use crate::console::Color;
use crate::dictation::INTERNAL_ERROR;

/// The reason in the log when nothing has gone wrong.
pub(super) const CLEAN: &str = "clean";

/// The setting of the user matters most. It gets this much more time, while the other steps go on.
const FOCUS_LOCK_EXTENSION: Duration = Duration::from_millis(2500);

/// What comes after the last step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Goal {
    Exit {
        reason: String,
        code: u8,
    },
    Restart,
    /// The program cannot work. Its icon stays, so that the user learns why and decides what to do.
    Wait,
}

/// A step that has not ended yet.
struct Pending {
    step: Step,
    begin: Duration,
    /// The end of the program does not wait longer.
    limit: Duration,
}

pub(super) struct Ending {
    context: Context,
    services: Services,
    goal: Goal,
    /// What happens to a video that is not complete yet.
    videos: ExportsAtExit,
    pending: Vec<Pending>,
    /// The focus lock comes first. After it everything else ends at the same time.
    are_services_ending: bool,
    is_saving_video: bool,
    /// The same, but when the time for it was looked at last.
    was_saving_video: bool,
    /// The user is reading what has become of the video.
    is_popup_open: bool,
}

impl Ending {
    pub(super) fn begin(context: &Context, services: Services, goal: Goal) -> Self {
        let mut ending = Self {
            context: context.clone(),
            services,
            goal,
            videos: ExportsAtExit::Finish,
            pending: vec![],
            are_services_ending: false,
            is_saving_video: false,
            was_saving_video: false,
            is_popup_open: false,
        };
        ending.announce();
        // Windows lets a program change this setting only while it is in the foreground. After a click in the
        // menu it still is.
        ending.begin_step(Step::FocusLock);
        // Ends what other threads wait for, for example the loading of the model.
        context.stopping.stop();
        if ending.pending.is_empty() {
            ending.end_services();
        }
        ending
    }

    fn announce(&self) {
        if self.goal == Goal::Wait {
            self.context.tray.set_status(TrayStatus::Failed);
        } else {
            self.context.tray.set_status(TrayStatus::Stopping);
            self.context.feedback.console.print(Color::Yellow, "Shutting down...");
        }
    }

    /// The latest wish counts. Who asks a second time to stop does not want to wait for a video.
    pub(super) fn change_goal(&mut self, goal: Goal) {
        let earlier = mem::replace(&mut self.goal, goal);
        if earlier == Goal::Wait {
            self.announce();
        } else if matches!(self.goal, Goal::Exit { .. }) {
            if matches!(earlier, Goal::Exit { .. }) {
                // The user is only impatient. The program ends for the first reason, perhaps a failure.
                self.goal = earlier;
            }
            self.give_videos_up();
        }
    }

    fn give_videos_up(&mut self) {
        self.videos = ExportsAtExit::Abandon;
        self.is_popup_open = false;
        if self.pending.iter().any(|pending| pending.step == Step::Screen) {
            // The second call ends the first one.
            self.begin_step(Step::Screen);
        }
    }

    /// The start may still create something while the program is ending.
    pub(super) fn add(&mut self, service: Service) {
        let step = self.services.add(service);
        if self.are_services_ending {
            self.begin_step(step);
        }
    }

    fn end_services(&mut self) {
        if mem::replace(&mut self.are_services_ending, true) {
            return;
        }
        self.is_saving_video = self.services.is_video_unfinished();
        self.was_saving_video = self.is_saving_video;
        let steps =
            [Step::Keys, Step::Insertion, Step::Audio, Step::Screen, Step::Engine, Step::EndpointMonitor];
        for step in steps {
            self.begin_step(step);
        }
    }

    fn begin_step(&mut self, step: Step) {
        let Some(job) = self.services.end(step, self.videos) else { return };
        self.wait_for(step, step.limit());
        let answer = Answer::new(&self.context.messages, Message::StepEnded(step));
        let log = Arc::clone(&self.context.feedback.log);
        let work = move || {
            let _answer = answer;
            if catch_unwind(AssertUnwindSafe(job)).is_err() {
                log.error(&failure(step, INTERNAL_ERROR));
            }
        };
        self.context.scheduler.spawn(step.name(), Box::new(work));
    }

    fn wait_for(&mut self, step: Step, duration: Duration) {
        let scheduler = &self.context.scheduler;
        let now = scheduler.elapsed();
        let limit = now + duration;
        match self.pending.iter_mut().find(|pending| pending.step == step) {
            Some(pending) => pending.limit = limit,
            None => self.pending.push(Pending { step, begin: now, limit }),
        }
        let messages = self.context.messages.clone();
        let remind = move || tell(&messages, Message::LimitReached(step));
        scheduler.after(duration, "limit", Box::new(remind));
    }

    pub(super) fn step_ended(&mut self, step: Step) {
        self.pending.retain(|pending| pending.step != step);
        match step {
            Step::FocusLock => self.end_services(),
            Step::Screen if self.is_saving_video && self.videos == ExportsAtExit::Finish => {
                self.is_popup_open = true;
                let messages = self.context.messages.clone();
                let close = move || tell(&messages, Message::PopupExpired);
                // The popup tells what has become of the video, and it ends with the program.
                self.context.scheduler.after(USUAL_LIFETIME, "popup", Box::new(close));
            }
            _ => {}
        }
    }

    pub(super) fn popup_expired(&mut self) {
        self.is_popup_open = false;
    }

    pub(super) fn limit_reached(&mut self, step: Step) {
        let now = self.context.scheduler.elapsed();
        let is_late = |pending: &&Pending| pending.step == step && pending.limit <= now;
        let Some(Pending { begin, .. }) = self.pending.iter().find(is_late) else {
            // The step has ended, or it has got more time.
            return;
        };
        let waited = (now - *begin).as_secs_f64();
        if step == Step::Screen && self.may_finish_video() {
            return self.wait_for(step, step.limit());
        }
        self.context.feedback.log.error(&failure(step, &format!("no answer for {waited:.1}s")));
        if self.are_services_ending {
            self.pending.retain(|pending| pending.step != step);
        } else {
            self.wait_for(step, FOCUS_LOCK_EXTENSION);
            self.end_services();
        }
    }

    /// This takes as long as it takes. The user has read that a second stop ends it.
    fn may_finish_video(&mut self) -> bool {
        // The step ends a moment after its video. So it gets its usual time once more.
        let was_saving = mem::replace(&mut self.was_saving_video, self.services.is_video_unfinished());
        self.videos == ExportsAtExit::Finish && was_saving
    }

    /// The exit code, as soon as everything has ended and the program may go.
    pub(super) fn finish(&mut self) -> Option<u8> {
        if !self.are_services_ending || self.is_popup_open || !self.pending.is_empty() {
            return None;
        }
        match &self.goal {
            Goal::Wait => None,
            Goal::Exit { reason, code } => {
                self.say_goodbye(reason);
                Some(*code)
            }
            Goal::Restart => match self.context.platform.restart() {
                Ok(()) => {
                    self.say_goodbye(CLEAN);
                    Some(0)
                }
                Err(error) => {
                    self.report_failed_restart(&error);
                    self.goal = Goal::Wait;
                    self.announce();
                    None
                }
            },
        }
    }

    fn say_goodbye(&self, reason: &str) {
        self.context.feedback.log.info(&format!("EXIT         | reason={reason}"));
        self.context.feedback.console.print(Color::Cyan, &format!("Bye! ({reason})"));
        self.context.program_log.line("=== Whisper stopped ===");
    }

    fn report_failed_restart(&self, error: &io::Error) {
        let error = error_text(error);
        self.context.program_log.line(&format!("Restart failed: {error}"));
        self.context.tray.balloon("Whisper: restart failed", &error, BalloonKind::Error);
    }
}

fn failure(step: Step, reason: &str) -> String {
    format!("EXIT_ERROR   | {} failed: {reason}", step.name())
}
