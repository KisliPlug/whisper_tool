//! Carries out what the rules of a session demand. Everything that takes time happens on other threads.

use std::sync::Arc;

use tool_core::audio_input::{AudioInput, START_LIMIT, StartError};
use tool_core::cue::Cue;
use tool_core::insertion::{TextOutput, WindowId};
use tool_core::notification::Notification;
use tool_core::recording_mode::RecordingMode;

use super::Context;
use super::message::{Answer, Message, tell};
use super::scheduler::Job;
use crate::console::Color;
use crate::dictation::{Dictation, FAILURE_TITLE, Feedback, INTERNAL_ERROR};
use crate::session::{Effect, Event, Session, SessionState};
use crate::voice_command::VoiceCommand;

pub(super) struct VoiceSession {
    context: Context,
    state: SessionState,
    /// The window in front when the key for the dictation went down.
    target: Option<WindowId>,
    audio: Arc<dyn AudioInput>,
    output: Arc<dyn TextOutput>,
    dictation: Arc<Dictation>,
    command: Arc<VoiceCommand>,
}

impl VoiceSession {
    pub(super) fn new(context: &Context, dictation: Dictation, command: VoiceCommand) -> Self {
        Self {
            context: context.clone(),
            state: SessionState::default(),
            target: None,
            audio: Arc::clone(&dictation.recognition.audio),
            output: Arc::clone(&dictation.output),
            dictation: Arc::new(dictation),
            command: Arc::new(command),
        }
    }

    pub(super) fn is_idle(&self) -> bool {
        self.state.is_idle()
    }

    /// Comes before the answer of the microphone, so it belongs to the current session.
    pub(super) fn remember_target(&mut self, target: Option<WindowId>) {
        self.target = target;
    }

    pub(super) fn handle(&mut self, event: Event) {
        let (state, effects) = self.state.step(event);
        self.state = state;
        for effect in effects {
            self.carry_out(effect);
        }
    }

    fn carry_out(&self, effect: Effect) {
        let Feedback { log, cues, .. } = &self.context.feedback;
        match effect {
            Effect::LogPress(mode) => log.info(&format!("KEY          | {} hotkey pressed", name(mode))),
            Effect::LogIgnoredPress(mode) => {
                log.info(&format!("KEY          | {} hotkey ignored: busy", name(mode)));
            }
            Effect::LogRelease(mode) => log.info(&format!("KEY          | {} hotkey released", name(mode))),
            Effect::StartAudio(session) => self.start_audio(session),
            Effect::AnnounceRecording { mode, microphone } => self.announce_recording(mode, &microphone),
            Effect::HideIndicator => self.context.indicator.hide(),
            Effect::PlayStopCue => cues.play(Cue::VoiceStop),
            Effect::Process(session) => self.process(session),
            Effect::ReportStartFailure { mode, microphone, error } => {
                self.report_start_failure(mode, microphone, &error);
            }
        }
    }

    fn start_audio(&self, session: Session) {
        let started =
            move |microphone, result| Message::Voice(Event::Started { session, microphone, result });
        let failure = Err(StartError::Failed(INTERNAL_ERROR.to_owned()));
        let messages = self.context.messages.clone();
        let answer = Answer::new(&messages, started(self.audio.device_label(), failure));
        let (audio, output) = (Arc::clone(&self.audio), Arc::clone(&self.output));
        let job = move || {
            if session.mode == RecordingMode::Voice {
                tell(&messages, Message::TargetCaptured(output.capture_target()));
            }
            answer.send(match audio.start() {
                Ok(info) => started(info.label, Ok(())),
                Err(error) => started(audio.device_label(), Err(error)),
            });
        };
        self.context.scheduler.spawn(&format!("audio-{}-start", name(session.mode)), Box::new(job));
    }

    fn announce_recording(&self, mode: RecordingMode, microphone: &str) {
        let Feedback { console, cues, .. } = &self.context.feedback;
        self.context.indicator.show(mode, Some(microphone));
        cues.play(Cue::VoiceStart);
        match mode {
            RecordingMode::Voice => console.print(Color::Red, "● Recording..."),
            RecordingMode::Command => console.print(Color::Magenta, "● Recording command..."),
        }
    }

    fn process(&self, session: Session) {
        let finished = Answer::new(&self.context.messages, Message::Voice(Event::Finished(session)));
        let target = self.target;
        let (thread, job): (_, Job) = match session.mode {
            RecordingMode::Voice => {
                let dictation = Arc::clone(&self.dictation);
                let job = move || {
                    let _finished = finished;
                    dictation.run(target);
                };
                ("dictation", Box::new(job))
            }
            RecordingMode::Command => {
                let command = Arc::clone(&self.command);
                let job = move || {
                    let _finished = finished;
                    command.run();
                };
                ("voice-command", Box::new(job))
            }
        };
        self.context.scheduler.spawn(thread, job);
    }

    fn report_start_failure(&self, mode: RecordingMode, microphone: String, error: &StartError) {
        let Feedback { log, console, notifier, cues } = &self.context.feedback;
        let mode = name(mode);
        let message = match error {
            StartError::TimedOut => {
                let limit = START_LIMIT.as_secs_f64();
                let what = format!("{mode} start timed out after {limit:.1}s; recorder replaced");
                log.warning(&format!("AUDIO_WARN   | {what}"));
                console.print(Color::Red, "Microphone start timed out; recorder reset.");
                "The selected microphone did not start in time. Recorder was reset; \
                 check input_device if this repeats."
                    .to_owned()
            }
            StartError::Failed(reason) => {
                log.error(&format!("AUDIO_ERROR  | {mode} start failed: {reason}"));
                console.print(Color::Red, &format!("Microphone start failed: {reason}"));
                format!("Could not start microphone recording: {reason}")
            }
        };
        cues.play(Cue::VoiceError);
        notifier.show(Notification::failure(FAILURE_TITLE, message).with_subject("Input", microphone));
    }
}

/// For the log.
fn name(mode: RecordingMode) -> &'static str {
    match mode {
        RecordingMode::Voice => "voice",
        RecordingMode::Command => "command",
    }
}
