//! The program at work: what the keys and the microphone menu set in motion.

use std::sync::Arc;

use tool_core::hotkey_event::{Edge, HotkeyEvent};
use tool_core::insertion::WindowId;
use tool_core::screen::ScreenControl;

use super::Context;
use super::focus_lock::FocusLock;
use super::keys::{Action, KeyActions, key_listener};
use super::microphone::Microphone;
use super::platform::EndCall;
use super::start::{Loaded, Preparation};
use super::voice::VoiceSession;
use crate::console::Color;
use crate::dictation::{Dictation, Recognition, Stopwatch};
use crate::session::Event;
use crate::voice_command::VoiceCommand;

pub(super) struct Running {
    context: Context,
    key_actions: KeyActions,
    voice: VoiceSession,
    focus_lock: Arc<FocusLock>,
    screen: Option<Arc<dyn ScreenControl>>,
    microphone: Arc<Microphone>,
    /// The user has named another microphone. It has to wait until no dictation is running.
    is_microphone_outdated: bool,
}

impl Running {
    /// Begins to listen to the keys. Returns what ends that, too.
    pub(super) fn start(
        context: &Context,
        preparation: Preparation,
        loaded: Loaded,
    ) -> Result<(Self, EndCall), String> {
        let Context { platform, feedback, scheduler, messages, stopping, .. } = context;
        let Preparation { settings, keys, key_actions, output, microphone, focus_lock } = preparation;
        let Loaded { engine, screen } = loaded;
        let stopwatch: Arc<dyn Stopwatch> = scheduler.clone();
        let recognition = Recognition {
            audio: Arc::clone(microphone.audio()),
            recognizer: engine,
            feedback: feedback.clone(),
            stopwatch,
            min_duration: settings.min_duration,
            stopping: stopping.clone(),
        };
        let (killer, language) = (platform.process_killer(), settings.command_language);
        let command = VoiceCommand { recognition: recognition.clone(), language, killer };
        let clipboard = platform.clipboard();
        let dictation = Dictation { recognition, output, clipboard, screen: screen.clone() };
        let voice = VoiceSession::new(context, dictation, command);
        // Last of all: a key that is pressed earlier would find nothing behind it.
        let end_keys = keys.start(key_listener(messages.clone()))?;
        feedback.console.print(Color::Green, "Listening...");
        let context = context.clone();
        let running = Self {
            context,
            key_actions,
            voice,
            focus_lock,
            screen,
            microphone,
            is_microphone_outdated: false,
        };
        Ok((running, end_keys))
    }

    pub(super) fn handle_key(&mut self, event: HotkeyEvent) {
        match (self.key_actions.action(event.binding), event.edge) {
            (Some(Action::Speak(mode)), Edge::Press) => self.handle_voice(Event::Press(mode)),
            (Some(Action::Speak(mode)), Edge::Release) => self.handle_voice(Event::Release(mode)),
            (Some(Action::ToggleFocusLock), Edge::Tap) => self.toggle_focus_lock(),
            (Some(Action::Screen(command)), Edge::Tap) => {
                if let Some(screen) = &self.screen {
                    screen.send(command);
                }
            }
            // Cannot happen: a key is either held or tapped, and every number belongs to an action.
            _ => {}
        }
    }

    fn toggle_focus_lock(&self) {
        self.context.feedback.log.info("KEY          | focus-lock hotkey tapped");
        let focus_lock = Arc::clone(&self.focus_lock);
        self.context.scheduler.spawn("focus-lock", Box::new(move || focus_lock.toggle()));
    }

    pub(super) fn remember_target(&mut self, target: Option<WindowId>) {
        self.voice.remember_target(target);
    }

    pub(super) fn handle_voice(&mut self, event: Event) {
        self.voice.handle(event);
        self.change_microphone_when_idle();
    }

    pub(super) fn change_microphone(&mut self) {
        self.is_microphone_outdated = true;
        self.change_microphone_when_idle();
    }

    fn change_microphone_when_idle(&mut self) {
        if self.is_microphone_outdated && self.voice.is_idle() {
            self.is_microphone_outdated = false;
            self.microphone.follow_choice();
        }
    }

    /// The sign for a recording disappears, and nothing begins any more.
    pub(super) fn stop(mut self) {
        self.voice.handle(Event::Stop);
    }
}
