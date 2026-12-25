//! The rules behind the two keys that are held while speaking: when a recording begins, when it ends and
//! what follows from it. Free of threads and devices; the runtime carries out the effects.

use tool_core::audio_input::StartError;
use tool_core::recording_mode::RecordingMode;

/// One press of a key and everything that follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    /// Never used twice, so that a late answer cannot be taken for the answer to a newer question.
    pub id: u64,
    pub mode: RecordingMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Press(RecordingMode),
    Release(RecordingMode),
    /// Answers [`Effect::StartAudio`]. `microphone` is its name for the user, also after a failure.
    Started {
        session: Session,
        microphone: String,
        result: Result<(), StartError>,
    },
    /// Answers [`Effect::Process`].
    Finished(Session),
    /// The program ends. Nothing begins after that.
    Stop,
}

/// What has to be done, in the order of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    LogPress(RecordingMode),
    /// Another session is not over yet.
    LogIgnoredPress(RecordingMode),
    LogRelease(RecordingMode),
    /// Open the microphone. That takes time, in which another window can come to the front. So a dictation
    /// remembers the window before: that is where the text belongs.
    StartAudio(Session),
    /// The microphone is open. The user may speak.
    AnnounceRecording {
        mode: RecordingMode,
        microphone: String,
    },
    HideIndicator,
    PlayStopCue,
    /// End the recording, recognize it and use the text.
    Process(Session),
    ReportStartFailure {
        mode: RecordingMode,
        microphone: String,
        error: StartError,
    },
}

/// At most one session exists at a time. Presses during it are ignored.
#[derive(Clone, Copy, Debug, Default)]
pub struct SessionState {
    phase: Phase,
    last_id: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    /// The microphone is being opened.
    Starting(Session),
    /// The microphone is still being opened, but the key is up again already.
    ReleasedEarly(Session),
    Recording(Session),
    Processing(Session),
    Closed,
}

impl SessionState {
    pub fn is_idle(self) -> bool {
        self.phase == Phase::Idle
    }

    #[must_use]
    pub fn step(self, event: Event) -> (Self, Vec<Effect>) {
        match event {
            Event::Press(mode) => self.press(mode),
            Event::Release(mode) => self.release(mode),
            Event::Started { session, microphone, result } => self.started(session, microphone, result),
            Event::Finished(session) if self.phase == Phase::Processing(session) => {
                self.enter(Phase::Idle, vec![])
            }
            Event::Finished(_) => self.stay(),
            Event::Stop => self.close(),
        }
    }

    fn press(self, mode: RecordingMode) -> (Self, Vec<Effect>) {
        match self.phase {
            Phase::Idle => {}
            Phase::Closed => return self.stay(),
            _ => return self.enter(self.phase, vec![Effect::LogIgnoredPress(mode)]),
        }
        let session = Session { id: self.last_id + 1, mode };
        let effects = vec![Effect::LogPress(mode), Effect::StartAudio(session)];
        (Self { phase: Phase::Starting(session), last_id: session.id }, effects)
    }

    fn release(self, mode: RecordingMode) -> (Self, Vec<Effect>) {
        let mut effects = vec![Effect::LogRelease(mode)];
        match self.phase {
            Phase::Starting(session) if session.mode == mode => {
                effects.extend([Effect::HideIndicator, Effect::PlayStopCue]);
                self.enter(Phase::ReleasedEarly(session), effects)
            }
            Phase::Recording(session) if session.mode == mode => {
                effects.extend([Effect::HideIndicator, Effect::PlayStopCue, Effect::Process(session)]);
                self.enter(Phase::Processing(session), effects)
            }
            Phase::Closed => self.stay(),
            _ => self.enter(self.phase, effects),
        }
    }

    fn started(
        self,
        session: Session,
        microphone: String,
        result: Result<(), StartError>,
    ) -> (Self, Vec<Effect>) {
        let mode = session.mode;
        let is_released = self.phase == Phase::ReleasedEarly(session);
        if !is_released && self.phase != Phase::Starting(session) {
            return self.stay();
        }
        match result {
            Err(error) => {
                let report = Effect::ReportStartFailure { mode, microphone, error };
                self.enter(Phase::Idle, vec![Effect::HideIndicator, report])
            }
            Ok(()) if is_released => self.enter(Phase::Processing(session), vec![Effect::Process(session)]),
            Ok(()) => {
                let announcement = Effect::AnnounceRecording { mode, microphone };
                self.enter(Phase::Recording(session), vec![announcement])
            }
        }
    }

    fn close(self) -> (Self, Vec<Effect>) {
        let is_indicator_visible = matches!(self.phase, Phase::Recording(_));
        let effects = if is_indicator_visible { vec![Effect::HideIndicator] } else { vec![] };
        self.enter(Phase::Closed, effects)
    }

    fn enter(self, phase: Phase, effects: Vec<Effect>) -> (Self, Vec<Effect>) {
        (Self { phase, ..self }, effects)
    }

    fn stay(self) -> (Self, Vec<Effect>) {
        (self, vec![])
    }
}

#[cfg(test)]
mod tests {
    use RecordingMode::{Command, Voice};

    use super::*;

    const FIRST: Session = Session { id: 1, mode: Voice };
    const SECOND: Session = Session { id: 2, mode: Voice };

    /// The state after some events, and the effects of the last one.
    fn after(events: &[Event]) -> (SessionState, Vec<Effect>) {
        events.iter().fold((SessionState::default(), vec![]), |(state, _), event| state.step(event.clone()))
    }

    fn started(session: Session, result: Result<(), StartError>) -> Event {
        Event::Started { session, microphone: "Mic".to_owned(), result }
    }

    #[test]
    fn a_dictation_goes_through_all_phases() {
        let (state, effects) = after(&[Event::Press(Voice)]);
        assert_eq!(effects, [Effect::LogPress(Voice), Effect::StartAudio(FIRST)]);

        let (state, effects) = state.step(started(FIRST, Ok(())));
        assert_eq!(
            effects,
            [Effect::AnnounceRecording { mode: Voice, microphone: "Mic".to_owned() }],
            "the user may speak only when the microphone is open"
        );

        let (state, effects) = state.step(Event::Release(Voice));
        let expected =
            [Effect::LogRelease(Voice), Effect::HideIndicator, Effect::PlayStopCue, Effect::Process(FIRST)];
        assert_eq!(effects, expected);
        assert!(!state.is_idle());

        let (state, effects) = state.step(Event::Finished(FIRST));
        assert_eq!(effects, []);
        assert!(state.is_idle());
    }

    #[test]
    fn a_press_is_ignored_until_the_session_is_over() {
        let phases: [&[Event]; 4] = [
            &[Event::Press(Voice)],
            &[Event::Press(Voice), Event::Release(Voice)],
            &[Event::Press(Voice), started(FIRST, Ok(()))],
            &[Event::Press(Voice), started(FIRST, Ok(())), Event::Release(Voice)],
        ];
        for events in phases {
            for mode in [Voice, Command] {
                let effects = after(events).0.step(Event::Press(mode)).1;
                assert_eq!(effects, [Effect::LogIgnoredPress(mode)], "{mode:?} after {events:?}");
            }
        }
    }

    #[test]
    fn a_release_that_belongs_to_nothing_is_only_logged() {
        assert_eq!(after(&[Event::Release(Voice)]).1, [Effect::LogRelease(Voice)]);
        let (state, effects) = after(&[Event::Press(Voice), started(FIRST, Ok(())), Event::Release(Command)]);
        assert_eq!(effects, [Effect::LogRelease(Command)]);
        assert!(state.step(Event::Release(Voice)).1.contains(&Effect::Process(FIRST)), "still recording");
    }

    #[test]
    fn a_release_before_the_microphone_is_open_waits_for_it() {
        let (state, effects) = after(&[Event::Press(Voice), Event::Release(Voice)]);
        assert_eq!(effects, [Effect::LogRelease(Voice), Effect::HideIndicator, Effect::PlayStopCue]);
        let (state, effects) = state.step(started(FIRST, Ok(())));
        assert_eq!(effects, [Effect::Process(FIRST)], "the user has let go, so nothing is announced");
        assert!(!state.is_idle());
    }

    #[test]
    fn a_failed_start_is_reported_once_and_frees_the_key() {
        for released in [false, true] {
            let mut events = vec![Event::Press(Voice)];
            if released {
                events.push(Event::Release(Voice));
            }
            events.push(started(FIRST, Err(StartError::TimedOut)));
            let (state, effects) = after(&events);
            let microphone = "Mic".to_owned();
            let report = Effect::ReportStartFailure { mode: Voice, microphone, error: StartError::TimedOut };
            assert_eq!(effects, [Effect::HideIndicator, report], "released: {released}");
            assert!(state.is_idle());
        }
    }

    #[test]
    fn answers_of_an_earlier_session_change_nothing() {
        let first = [Event::Press(Voice), started(FIRST, Err(StartError::TimedOut)), Event::Press(Voice)];
        let (state, _) = after(&first);
        for late in [started(FIRST, Ok(())), Event::Finished(FIRST), Event::Finished(SECOND)] {
            let (state, effects) = state.step(late);
            assert_eq!(effects, []);
            let announced = state.step(started(SECOND, Ok(()))).1;
            assert!(matches!(announced[..], [Effect::AnnounceRecording { .. }]), "{announced:?}");
        }
    }

    #[test]
    fn nothing_begins_after_the_stop() {
        let (state, effects) = after(&[Event::Press(Voice), started(FIRST, Ok(())), Event::Stop]);
        assert_eq!(effects, [Effect::HideIndicator]);
        for event in [Event::Press(Voice), Event::Release(Voice), started(FIRST, Ok(())), Event::Stop] {
            assert_eq!(state.step(event).1, []);
        }
    }
}
