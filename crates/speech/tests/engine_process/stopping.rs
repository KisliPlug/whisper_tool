//! Every way to stop, at every moment. The fixture waits for the end of the processes.

use std::sync::{Arc, OnceLock};
use std::thread;

use tool_core::speech::{
    EngineEvent, EngineListener, LanguageRequest, LoadedEngine, SpeechEngine, StartFailure,
};
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::harness::Test;

use crate::fixture::{Fixture, Running, ready, recorder};
use crate::scripted_engine::Step;

pub(crate) const TESTS: &[Test] = &[
    ("the_switch_ends_a_start_that_hangs", the_switch_ends_a_start_that_hangs),
    ("the_switch_has_no_effect_after_the_start", the_switch_has_no_effect_after_the_start),
    ("a_process_ends_at_the_stop", a_process_ends_at_the_stop),
    ("the_stop_ends_a_phrase_that_hangs", the_stop_ends_a_phrase_that_hangs),
    ("the_stop_prevents_a_restart", the_stop_prevents_a_restart),
    ("the_stop_ends_a_restart_that_hangs", the_stop_ends_a_restart_that_hangs),
    ("a_dropped_engine_ends_its_process", a_dropped_engine_ends_its_process),
];

const STOPPED: &str = "the speech recognition has been stopped";

/// Lets the test know that the process has come so far. After that it does nothing any more.
fn hang() -> [Step; 2] {
    [Step::Complain("hanging".to_owned()), Step::Hang]
}

fn the_switch_ends_a_start_that_hangs() {
    let fixture = Fixture::new(&[hang().to_vec()]).on_device("auto");
    let stop = StopSwitch::new();
    let (listener, events) = recorder();
    thread::scope(|scope| {
        let launch = scope.spawn(|| fixture.launch(&stop, listener).err());
        fixture.wait_for_complaint();
        stop.stop();
        assert_eq!(launch.join().unwrap(), Some(StartFailure::Stopped));
    });
    assert_eq!(events.iter().count(), 1, "only `Loading`, no word about the graphics card");
    assert_eq!(fixture.starts(), 1);
}

fn the_switch_has_no_effect_after_the_start() {
    let fixture = Fixture::new(&[vec![ready()]]);
    let stop = StopSwitch::new();
    let LoadedEngine { engine, .. } = fixture.launch(&stop, recorder().0).unwrap();
    stop.stop();
    assert!(engine.transcribe(&[0.5], &LanguageRequest::Configured).is_ok());
}

fn a_process_ends_at_the_stop() {
    for script in [vec![ready()], vec![ready(), Step::Hang]] {
        let fixture = Fixture::new(&[script]);
        let running = fixture.start();
        running.engine.stop();
        assert_eq!(running.transcribe(&[0.5]).unwrap_err(), STOPPED);
        // The second stop has nothing to do, and nobody takes the end for a crash.
        assert_eq!(running.stop().len(), 1, "only `Loading`");
    }
}

fn the_stop_ends_a_phrase_that_hangs() {
    let script = [ready(), Step::Listen].into_iter().chain(hang()).collect();
    let fixture = Fixture::new(&[script]);
    let running = fixture.start();
    let engine = &running.engine;
    thread::scope(|scope| {
        // One is with the process, the other one waits for its turn.
        let phrases = [0.5, 1.5].map(|sample| {
            scope.spawn(move || engine.transcribe(&[sample], &LanguageRequest::Configured).unwrap_err())
        });
        fixture.wait_for_complaint();
        engine.stop();
        for phrase in phrases {
            assert_eq!(phrase.join().unwrap().0, STOPPED);
        }
    });
    assert_eq!(running.stop().len(), 1, "only `Loading`");
}

fn the_stop_prevents_a_restart() {
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, Step::Exit(3)]]);
    let slot: Arc<OnceLock<Arc<dyn SpeechEngine>>> = Arc::default();
    let (record, events) = recorder();
    let stopped = Arc::clone(&slot);
    let listener: EngineListener = Arc::new(move |event| {
        if matches!(event, EngineEvent::Crashed { .. }) {
            stopped.get().unwrap().stop();
        }
        record(event);
    });
    let engine = fixture.launch(&StopSwitch::new(), listener).unwrap().engine;
    let engine = slot.get_or_init(|| engine);
    let transcribe = || engine.transcribe(&[0.5], &LanguageRequest::Configured).unwrap_err().0;
    assert!(transcribe().contains("has ended"));
    assert_eq!(events.iter().count(), 2, "`Loading` and `Crashed`");
    assert_eq!(transcribe(), STOPPED);
    assert_eq!(fixture.starts(), 1);
}

fn the_stop_ends_a_restart_that_hangs() {
    let fixture = Fixture::new(&[vec![ready(), Step::Listen, Step::Exit(3)], hang().to_vec()]);
    let running = fixture.start();
    assert!(running.transcribe(&[0.5]).is_err());
    let engine = &running.engine;
    thread::scope(|scope| {
        let phrase = scope.spawn(|| engine.transcribe(&[0.5], &LanguageRequest::Configured));
        fixture.wait_for_complaint();
        engine.stop();
        assert_eq!(phrase.join().unwrap().unwrap_err().0, STOPPED);
    });
    assert_eq!(running.stop().len(), 2, "`Loading` and `Crashed`");
}

fn a_dropped_engine_ends_its_process() {
    let fixture = Fixture::new(&[vec![ready()]]);
    let Running { engine, events, .. } = fixture.start();
    drop(engine);
    assert_eq!(events.iter().count(), 1, "only `Loading`");
}
