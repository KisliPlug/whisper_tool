//! The channel on which the session thread hears about everything.

use std::sync::mpsc::{Receiver, Sender, channel};

use tool_core::hotkey_event::HotkeyEvent;
use tool_core::insertion::WindowId;
use tool_core::speech::StartFailure;
use tool_core::tray::TrayCommand;

use super::services::{Service, Step};
use super::start::Loaded;
use crate::session;

/// Who wants the program to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The user in the menu, or a script with the stop file.
    Requested,
    /// `Ctrl+C` in the console, or a signal.
    Interrupted,
    /// The thread behind the tray icon and the popups has ended, so nobody could end the program any more.
    WindowsFailed,
}

pub(super) enum Message {
    Key(HotkeyEvent),
    /// Nobody listens to the keys any more.
    KeysEnded,
    /// The window in front, taken right before the microphone opens for a dictation.
    TargetCaptured(Option<WindowId>),
    Voice(session::Event),
    Tray(TrayCommand),
    Stop(StopReason),
    /// Something new runs and has to be ended with the program.
    Created(Service),
    /// Answers the steps of the start that take time.
    StartEnded(Result<Loaded, StartFailure>),
    /// The user has named a microphone, in the menu or in the file.
    MicrophoneChosen,
    /// The recognition has crashed too often and stays down.
    EngineGaveUp,
    StepEnded(Step),
    LimitReached(Step),
    /// The user had enough time to read the last popup.
    PopupExpired,
}

/// What the user and the system want from the program. Every thread may have a copy.
#[derive(Clone)]
pub struct Requests(Sender<Message>);

/// Belongs to one [`Runtime`](super::Runtime). Requests wait here until it runs.
pub struct Inbox {
    pub(super) sender: Sender<Message>,
    pub(super) receiver: Receiver<Message>,
}

/// The tray icon exists before everything else, so it needs a place for its requests from the beginning.
pub fn inbox() -> (Requests, Inbox) {
    let (sender, receiver) = channel();
    (Requests(sender.clone()), Inbox { sender, receiver })
}

impl Requests {
    pub fn tray(&self, command: TrayCommand) {
        tell(&self.0, Message::Tray(command));
    }

    pub fn stop(&self, reason: StopReason) {
        tell(&self.0, Message::Stop(reason));
    }
}

pub(super) fn tell(session_thread: &Sender<Message>, message: Message) {
    // Fails only when the session thread has ended. Then nobody has to know anything any more.
    let _ = session_thread.send(message);
}

/// An answer that arrives in any case: also after a panic, and when no thread could be created for the work.
pub(super) struct Answer {
    session_thread: Sender<Message>,
    message: Option<Message>,
}

impl Answer {
    /// `fallback` is sent when the work ends without [`send`](Self::send).
    pub(super) fn new(session_thread: &Sender<Message>, fallback: Message) -> Self {
        Self { session_thread: session_thread.clone(), message: Some(fallback) }
    }

    pub(super) fn send(mut self, message: Message) {
        self.message = Some(message);
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        if let Some(message) = self.message.take() {
            tell(&self.session_thread, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    fn reasons(inbox: &Inbox) -> Vec<StopReason> {
        let reason = |message| match message {
            Message::Stop(reason) => reason,
            _ => panic!("another message"),
        };
        inbox.receiver.try_iter().map(reason).collect()
    }

    #[test]
    fn work_that_panics_is_answered_with_the_fallback() {
        let (_, inbox) = inbox();
        let answer = Answer::new(&inbox.sender, Message::Stop(StopReason::Interrupted));
        let work = move || {
            let _answer = answer;
            panic!("on purpose");
        };
        assert!(catch_unwind(std::panic::AssertUnwindSafe(work)).is_err());
        assert_eq!(reasons(&inbox), [StopReason::Interrupted]);
    }

    #[test]
    fn work_that_ends_well_is_answered_once() {
        let (_, inbox) = inbox();
        let answer = Answer::new(&inbox.sender, Message::Stop(StopReason::Interrupted));
        answer.send(Message::Stop(StopReason::Requested));
        assert_eq!(reasons(&inbox), [StopReason::Requested]);
    }

    #[test]
    fn requests_after_the_end_are_dropped() {
        let (requests, inbox) = inbox();
        drop(inbox);
        requests.stop(StopReason::Requested);
        requests.tray(TrayCommand::Stop);
    }
}
