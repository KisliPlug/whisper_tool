//! Phrases, crashes and restarts.

use std::thread;

use tool_core::speech::{EngineEvent, LanguageRequest, RecognitionError, Transcript};
use tool_fixtures::harness::Test;
use tool_speech::protocol::{Answer, FailureKind};

use crate::fixture::{Fixture, not_ready, ready, say};
use crate::scripted_engine::Step;

pub(crate) const TESTS: &[Test] = &[
    ("a_phrase_and_its_languages_reach_the_process", a_phrase_and_its_languages_reach_the_process),
    ("a_long_phrase_fits_through_the_pipe", a_long_phrase_fits_through_the_pipe),
    ("every_caller_gets_its_own_answer", every_caller_gets_its_own_answer),
    ("a_refused_phrase_leaves_the_process_alone", a_refused_phrase_leaves_the_process_alone),
    ("a_crash_costs_one_phrase", a_crash_costs_one_phrase),
    ("a_crash_between_phrases_is_repaired", a_crash_between_phrases_is_repaired),
    ("a_failed_restart_is_repeated", a_failed_restart_is_repeated),
    ("a_broken_answer_is_not_quoted", a_broken_answer_is_not_quoted),
];

fn answer(result: Result<(), &str>) -> Step {
    let result = result.map(|()| Transcript::default()).map_err(|reason| RecognitionError(reason.to_owned()));
    say(&Answer::from(result))
}

fn crashed(reason: &str) -> EngineEvent {
    EngineEvent::Crashed { reason: reason.to_owned() }
}

/// What the client says about a process that has ended with the exit code 3.
const ENDED: &str = if cfg!(windows) {
    "the recognition process has ended (exit code: 3)"
} else {
    "the recognition process has ended (exit status: 3)"
};

const UNEXPECTED: &str = "the recognition process has sent something unexpected";

fn a_phrase_and_its_languages_reach_the_process() {
    let fixture = Fixture::new(&[vec![ready()]]);
    let running = fixture.start();
    let phrase = [0.5, -0.25];
    let expected = r#"own.bin, beam 3, ["ru", "en"], 2 samples from Some(0.5)"#;
    assert_eq!(running.transcribe(&phrase).unwrap(), expected);
    let forced = LanguageRequest::Forced("de".to_owned());
    let expected = r#"own.bin, beam 3, ["de"], 2 samples from Some(0.5)"#;
    assert_eq!(running.engine.transcribe(&phrase, &forced).unwrap().text, expected);
    let unknown = LanguageRequest::Forced("xx".to_owned());
    assert!(running.engine.transcribe(&phrase, &unknown).is_err());
}

fn a_long_phrase_fits_through_the_pipe() {
    let fixture = Fixture::new(&[vec![ready()]]);
    let minute = vec![0.125; 60 * 16_000];
    let text = fixture.start().transcribe(&minute).unwrap();
    assert!(text.ends_with("960000 samples from Some(0.125)"), "{text}");
}

fn every_caller_gets_its_own_answer() {
    let fixture = Fixture::new(&[vec![ready()]]);
    let running = fixture.start();
    thread::scope(|scope| {
        for number in [1.5, 2.5, 3.5, 4.5] {
            let running = &running.engine;
            scope.spawn(move || {
                for count in 1..=5 {
                    let phrase = vec![number; count];
                    let text = running.transcribe(&phrase, &LanguageRequest::Configured).unwrap().text;
                    assert!(text.ends_with(&format!("{count} samples from Some({number:?})")), "{text}");
                }
            });
        }
    });
}

fn a_refused_phrase_leaves_the_process_alone() {
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, answer(Err("not enough memory"))]]);
    let running = fixture.start();
    assert_eq!(running.transcribe(&[0.5]).unwrap_err(), "not enough memory");
    assert!(running.transcribe(&[0.5]).is_ok());
    assert_eq!(running.stop().len(), 1, "only `Loading`");
}

fn a_crash_costs_one_phrase() {
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, Step::Exit(3)], vec![ready()]]);
    let running = fixture.start();
    assert_eq!(running.transcribe(&[0.5]).unwrap_err(), ENDED);
    // The process has only just ended, so this phrase waits for the next one.
    assert!(running.transcribe(&[0.5]).is_ok());
    let report = running.report.clone();
    let events = running.stop();
    assert_eq!(events[1..], [crashed(ENDED), EngineEvent::Restarted(report)]);
}

fn a_crash_between_phrases_is_repaired() {
    // An answer that nobody has asked for would be taken for the answer to the next phrase.
    for (step, reason) in [(Step::Exit(3), ENDED), (answer(Ok(())), UNEXPECTED)] {
        let fixture = Fixture::new(&[vec![ready(), step], vec![ready()]]);
        let running = fixture.start();
        assert!(matches!(running.events.recv().unwrap(), EngineEvent::Loading { .. }));
        assert_eq!(running.events.recv().unwrap(), crashed(reason));
        assert_eq!(running.events.recv().unwrap(), EngineEvent::Restarted(running.report.clone()));
        assert!(running.transcribe(&[0.5]).unwrap().ends_with("1 samples from Some(0.5)"));
    }
}

fn a_failed_restart_is_repeated() {
    let busy = not_ready(FailureKind::Device, "the card is busy");
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, Step::Exit(3)], vec![busy], vec![ready()]]);
    let running = fixture.start();
    assert!(running.transcribe(&[0.5]).is_err());
    assert!(running.transcribe(&[0.5]).is_ok());
    let report = running.report.clone();
    let expected = [crashed(ENDED), crashed("the card is busy"), EngineEvent::Restarted(report)];
    assert_eq!(running.stop()[1..], expected);
}

fn a_broken_answer_is_not_quoted() {
    let broken = Step::Say(r#"{"transcript": "my secret"}"#.to_owned());
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, broken], vec![ready()]]);
    assert_eq!(fixture.start().transcribe(&[0.5]).unwrap_err(), UNEXPECTED);
}
