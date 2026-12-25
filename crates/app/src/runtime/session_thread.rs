//! The thread that decides what happens next.

use std::mem;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use tool_core::config::Settings;
use tool_core::cue::{Cue, CuePlayer};
use tool_core::notification::Notification;
use tool_core::speech::StartFailure;
use tool_core::stop_switch::StopSwitch;
use tool_core::tray::{BalloonKind, TrayCommand, TrayStatus};

use super::message::{Answer, Inbox, Message, StopReason, tell};
use super::microphone::Microphone;
use super::running::Running;
use super::services::{Service, Services};
use super::start::{Loaded, Loading, Preparation};
use super::stop::{CLEAN, Ending, Goal};
use super::stop_file::StopFile;
use super::{AfterFailedStart, BannerCall, Context, Parts, ProgramFacts};
use crate::console::Color;
use crate::dictation::{INTERNAL_ERROR, guarded};

/// Exit code of a program that could not work.
const FAILURE: u8 = 1;
/// How soon the stop file is noticed.
const STOP_FILE_PAUSE: Duration = Duration::from_millis(250);
/// The reason of a failed start is longer than the usual popup, and more important.
const FAILURE_LIFETIME: Duration = Duration::from_secs(8);

/// Everything between the first check of the settings and the exit code.
pub struct Runtime {
    context: Context,
    messages: Receiver<Message>,
    after_failed_start: AfterFailedStart,
    phase: Phase,
    /// What has to be ended with the program. [`Ending`] takes it over.
    services: Services,
    /// The defaults when `config.yaml` cannot be used.
    settings: Settings,
    /// For the menu. Exists from the moment when the start succeeds or fails.
    microphone: Option<Arc<Microphone>>,
    /// Used when nobody has to look for the stop file any more.
    finished: StopSwitch,
}

enum Phase {
    /// The model is being loaded. What has been prepared waits here for it.
    Starting(Option<Preparation>),
    Running(Running),
    Ending(Ending),
}

impl Runtime {
    /// Checks the settings and begins to load the model. Call [`run`](Self::run) next.
    pub fn start(parts: Parts, inbox: Inbox) -> Self {
        let mut feedback = parts.feedback;
        if parts.settings.as_ref().is_ok_and(|settings| !settings.sound_feedback) {
            feedback.cues = Arc::new(Silence);
        }
        let context = Context {
            platform: parts.platform,
            feedback,
            program_log: parts.program_log,
            indicator: parts.indicator,
            tray: parts.tray,
            scheduler: parts.scheduler,
            messages: inbox.sender,
            stopping: StopSwitch::new(),
        };
        let mut runtime = Self {
            context,
            messages: inbox.receiver,
            after_failed_start: parts.program.after_failed_start,
            phase: Phase::Starting(None),
            services: Services::default(),
            settings: parts.settings.clone().unwrap_or_default(),
            microphone: None,
            finished: StopSwitch::new(),
        };
        runtime.watch_stop_file(parts.stop_file);
        let prepare = |settings| guarded(|| Preparation::new(&runtime.context, settings));
        match parts.settings.and_then(prepare) {
            Ok(preparation) => runtime.load(preparation, parts.program, parts.show_banner),
            Err(reason) => runtime.fail(Failure::of_start(reason)),
        }
        runtime
    }

    /// Works also when nothing else does, so that a script can end the program in any state.
    fn watch_stop_file(&self, path: PathBuf) {
        let mut file = StopFile::new(path, Arc::clone(&self.context.feedback.log));
        file.prepare();
        let (messages, finished) = (self.context.messages.clone(), self.finished.clone());
        let look = move || {
            if finished.is_stopped() {
                return ControlFlow::Break(());
            }
            file.check(|| tell(&messages, Message::Stop(StopReason::Requested)));
            ControlFlow::Continue(())
        };
        self.context.scheduler.repeat(STOP_FILE_PAUSE, "stop-file", Box::new(look));
    }

    fn load(&mut self, preparation: Preparation, program: ProgramFacts, show_banner: BannerCall) {
        let Preparation { settings, output, microphone, focus_lock, .. } = &preparation;
        self.services.output = Some(Arc::clone(output));
        self.services.audio = Some(Arc::clone(microphone.audio()));
        self.services.focus_lock = Some(Arc::clone(focus_lock));
        self.microphone = Some(Arc::clone(microphone));
        microphone.begin();
        self.announce_start(&program);
        let loading = Loading {
            context: self.context.clone(),
            program,
            settings: settings.clone(),
            microphone: Arc::clone(microphone),
            focus_lock: Arc::clone(focus_lock),
            show_banner,
        };
        let failure = StartFailure::Failed(INTERNAL_ERROR.to_owned());
        let answer = Answer::new(&self.context.messages, Message::StartEnded(Err(failure)));
        let job = move || answer.send(Message::StartEnded(loading.run()));
        self.context.scheduler.spawn("start", Box::new(job));
        self.phase = Phase::Starting(Some(preparation));
    }

    fn announce_start(&self, program: &ProgramFacts) {
        let Context { tray, program_log, .. } = &self.context;
        let process_id = program.process_id;
        tray.set_status(TrayStatus::Running { process_id });
        program_log.line(&format!("Whisper started (pid {process_id})"));
        if program.is_restarted {
            tray.balloon("Whisper", "Restarted.", BalloonKind::Info);
        } else {
            tray.balloon(
                "Whisper started",
                "The speech model is loading. The keys work when it is ready.",
                BalloonKind::Info,
            );
        }
    }

    /// Returns the exit code when everything has ended and the program may go.
    pub fn run(mut self) -> u8 {
        loop {
            if let Some(code) = self.finish() {
                return code;
            }
            match self.messages.recv() {
                Ok(message) => self.handle(message),
                // Never happens, because this thread could send a message itself.
                Err(_) => return FAILURE,
            }
        }
    }

    /// Like [`run`](Self::run), but returns when no message is left. For tests that decide about time and
    /// threads themselves.
    pub fn handle_waiting(&mut self) -> Option<u8> {
        loop {
            if let Some(code) = self.finish() {
                return Some(code);
            }
            let Ok(message) = self.messages.try_recv() else { return None };
            self.handle(message);
        }
    }

    fn finish(&mut self) -> Option<u8> {
        let Phase::Ending(ending) = &mut self.phase else { return None };
        let code = ending.finish()?;
        self.finished.stop();
        Some(code)
    }

    /// One bad message is no reason to end the program. The panic hook has written the details to the log.
    fn handle(&mut self, message: Message) {
        let result = catch_unwind(AssertUnwindSafe(|| self.dispatch(message)));
        if let Err(panic) = result
            && matches!(self.phase, Phase::Ending(_))
        {
            // An end that does not go on is worse than a sudden one.
            resume_unwind(panic);
        }
    }

    fn dispatch(&mut self, message: Message) {
        match message {
            Message::Tray(command) => self.obey(command),
            Message::Stop(reason) => self.stop(reason),
            Message::Created(service) => self.keep(service),
            Message::StartEnded(result) => self.finish_start(result),
            Message::EngineGaveUp => self.show_failed_engine(),
            Message::KeysEnded => self.give_up_without_keys(),
            Message::Key(event) => self.while_running(|running| running.handle_key(event)),
            Message::Voice(event) => self.while_running(|running| running.handle_voice(event)),
            Message::TargetCaptured(target) => self.while_running(|running| running.remember_target(target)),
            Message::MicrophoneChosen => self.while_running(Running::change_microphone),
            Message::StepEnded(step) => self.while_ending(|ending| ending.step_ended(step)),
            Message::LimitReached(step) => self.while_ending(|ending| ending.limit_reached(step)),
            Message::PopupExpired => self.while_ending(Ending::popup_expired),
        }
    }

    /// In every other phase the message means nothing yet, or nothing any more.
    fn while_running(&mut self, handle: impl FnOnce(&mut Running)) {
        if let Phase::Running(running) = &mut self.phase {
            handle(running);
        }
    }

    fn while_ending(&mut self, handle: impl FnOnce(&mut Ending)) {
        if let Phase::Ending(ending) = &mut self.phase {
            handle(ending);
        }
    }

    fn obey(&mut self, command: TrayCommand) {
        let Context { program_log, tray, .. } = &self.context;
        match command {
            TrayCommand::Stop => {
                program_log.line("Tray: stop requested");
                self.stop(StopReason::Requested);
            }
            TrayCommand::Restart => {
                program_log.line("Tray: restart requested");
                tray.balloon("Whisper", "Restarting...", BalloonKind::Info);
                self.end(Goal::Restart);
            }
            TrayCommand::ChooseMicrophone(choice) => {
                // Without it the menu offers no microphones.
                if let Some(microphone) = &self.microphone {
                    microphone.choose(choice);
                }
            }
            TrayCommand::RefreshMicrophones => {
                if let Some(microphone) = &self.microphone {
                    microphone.refresh_devices();
                }
            }
        }
    }

    fn stop(&mut self, reason: StopReason) {
        let (reason, code) = match reason {
            StopReason::Requested => (CLEAN, 0),
            StopReason::Interrupted => ("keyboard_interrupt", 0),
            StopReason::WindowsFailed => ("exception: the windows do not work any more", FAILURE),
        };
        self.end(Goal::Exit { reason: reason.to_owned(), code });
    }

    fn end(&mut self, goal: Goal) {
        if let Phase::Ending(ending) = &mut self.phase {
            return ending.change_goal(goal);
        }
        let ending = Ending::begin(&self.context, mem::take(&mut self.services), goal);
        if let Phase::Running(running) = mem::replace(&mut self.phase, Phase::Ending(ending)) {
            running.stop();
        }
    }

    fn keep(&mut self, service: Service) {
        if let Phase::Ending(ending) = &mut self.phase {
            ending.add(service);
        } else {
            self.services.add(service);
        }
    }

    fn finish_start(&mut self, result: Result<Loaded, StartFailure>) {
        let Phase::Starting(preparation) = &mut self.phase else { return };
        let Some(preparation) = preparation.take() else { return };
        let begin = |loaded| guarded(|| Running::start(&self.context, preparation, loaded));
        match result.map_err(|failure| failure.to_string()).and_then(begin) {
            Ok((mut running, end_keys)) => {
                self.services.keys = Some(end_keys);
                // The user may have chosen another microphone in the meantime.
                running.change_microphone();
                self.phase = Phase::Running(running);
            }
            Err(reason) => self.fail(Failure::of_start(reason)),
        }
    }

    /// Screenshots and the keys still work. Only the user can decide whether to restart.
    fn show_failed_engine(&self) {
        if !matches!(self.phase, Phase::Ending(_)) {
            self.context.tray.set_status(TrayStatus::Failed);
        }
    }

    fn give_up_without_keys(&mut self) {
        if matches!(self.phase, Phase::Running(_)) {
            self.fail(Failure::of_keys());
        }
    }

    fn fail(&mut self, failure: Failure) {
        let Failure { title, reason, activity, program } = failure;
        let Context { feedback, program_log, tray, .. } = &self.context;
        feedback.log.error(&activity);
        program_log.line(&program);
        feedback.console.print(Color::Red, &format!("{title}: {reason}"));
        let popup = Notification::failure(title, reason.as_str());
        feedback.notifier.show(popup.with_lifetime(FAILURE_LIFETIME));
        tray.balloon(title, &reason, BalloonKind::Error);
        match self.after_failed_start {
            AfterFailedStart::Exit => {
                self.end(Goal::Exit { reason: format!("exception: {reason}"), code: FAILURE });
            }
            AfterFailedStart::Wait => {
                self.end(Goal::Wait);
                self.offer_microphones();
            }
        }
    }

    /// The menu still works, so that the user can choose another microphone before the next start. The audio
    /// service of the program has been closed, so the list comes from a new one.
    fn offer_microphones(&mut self) {
        let context = Context { stopping: StopSwitch::new(), ..self.context.clone() };
        let microphone = Arc::new(Microphone::new(&context, &self.settings));
        microphone.begin();
        self.microphone = Some(microphone);
    }
}

/// Why the program cannot work.
struct Failure {
    /// For the popup.
    title: &'static str,
    reason: String,
    /// The lines for the two logs.
    activity: String,
    program: String,
}

impl Failure {
    fn of_start(reason: String) -> Self {
        Self {
            title: "Whisper: startup failed",
            activity: format!("FATAL        | run() crashed before hotkey loop: {reason}"),
            program: format!("FATAL during startup: {reason}"),
            reason,
        }
    }

    fn of_keys() -> Self {
        let reason = "The hotkeys do not work any more. Restart Whisper.".to_owned();
        Self {
            title: "Whisper: hotkeys failed",
            activity: "FATAL        | hotkey manager wait() crashed".to_owned(),
            program: format!("FATAL: {reason}"),
            reason,
        }
    }
}

/// For a user who does not want to hear the beeps of a dictation.
struct Silence;

impl CuePlayer for Silence {
    fn play(&self, _: Cue) {}
}
