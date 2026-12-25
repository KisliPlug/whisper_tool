//! A whole service on a driver that hangs, answers too late or takes the audio thread with it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Scope};
use std::time::Instant;

use tool_core::activity_log::Severity;
use tool_core::config::Settings;

use super::*;
use crate::stage::{Action, BUILT_IN, Event, PATIENCE, Stage, WEBCAM};

/// Only for calls that nobody answers, because the driver hangs.
const BRIEF: Duration = Duration::from_millis(30);

const OPENING_WEBCAM: Event = Event::Opening(WEBCAM, 16_000);

/// Waits long for every answer, and lets no time pass at the end of a recording.
fn service_on(stage: &Stage) -> AudioService {
    let options = AudioOptions {
        device: DeviceReference::parse("webcam"),
        sample_rate: 16_000,
        input_sample_rate: Some(16_000),
        keepalive: Duration::from_secs(3600),
    };
    let limits = Limits {
        start: PATIENCE,
        warm_up: PATIENCE,
        stop: PATIENCE,
        list_devices: PATIENCE,
        close: PATIENCE,
    };
    AudioService { limits, pause: Box::new(|_| {}), ..AudioService::with_ports(options, stage.ports()) }
}

/// A service on a webcam that hangs. The device list has to come soon, or else the thread is given up.
fn service_on_hanging_webcam(stage: &Stage) -> AudioService {
    stage.hang(WEBCAM);
    let mut service = service_on(stage);
    service.limits.list_devices = BRIEF;
    service
}

/// The audio thread gets stuck in the driver, and another call gives it up. The start goes on waiting.
fn lose_thread<'scope>(scope: &'scope Scope<'scope, '_>, service: &'scope AudioService, stage: &Stage) {
    scope.spawn(move || service.start());
    stage.events_until(&OPENING_WEBCAM);
    assert_eq!(service.devices(), Err(AudioError("the audio driver does not answer".to_owned())));
}

fn logged(severity: Severity, line: &str) -> Event {
    Event::Logged(severity, line.to_owned())
}

#[test]
fn a_recording_comes_with_the_name_of_its_microphone() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    let info = service.start().unwrap();
    assert_eq!(info.label, "Webcam · MME");
    stage.play(&[0.5; 4], false);
    assert_eq!(service.ports.level.get(), 0.5);

    let recording = service.stop().unwrap().unwrap();
    assert_eq!((recording.samples, recording.sample_rate), (vec![0.5; 4], 16_000));
    assert_eq!(recording.input, info.description);
    assert_eq!(service.stop(), Ok(None));
}

#[test]
fn the_end_of_the_last_word_belongs_to_the_recording() {
    let stage = Stage::with_webcam();
    let driver = stage.clone();
    let mut service = service_on(&stage);
    service.pause = Box::new(move |time| {
        assert_eq!(time, Duration::from_millis(150));
        driver.play(&[0.25; 2], false);
    });
    service.start().unwrap();
    stage.play(&[0.5; 2], false);
    assert_eq!(service.stop().unwrap().unwrap().samples, [0.5, 0.5, 0.25, 0.25]);
}

/// So a press of 0.4 s is long enough, although `min_duration` is 0.5 s.
#[test]
fn the_time_after_the_release_counts_as_a_part_of_the_recording() {
    let stage = Stage::with_webcam();
    let driver = stage.clone();
    let mut service = service_on(&stage);
    let play = |stage: &Stage, time: Duration| stage.play(&vec![0.5; time.as_millis() as usize * 16], false);
    service.pause = Box::new(move |time| play(&driver, time));
    service.warm_up().unwrap();
    service.start().unwrap();
    play(&stage, Duration::from_millis(400));
    let duration = service.stop().unwrap().unwrap().duration_seconds();
    assert_eq!(duration, 0.55);
    assert!(duration > Settings::default().min_duration);
}

#[test]
fn an_unused_microphone_is_closed_after_a_while() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    lock(&service.state).options.keepalive = Duration::from_millis(1);
    service.warm_up().unwrap();
    stage.events_until(&Event::Closing(WEBCAM));

    service.start().unwrap();
    stage.play(&[0.5], false);
    assert_eq!(service.stop().unwrap().unwrap().samples, [0.5]);
}

#[test]
fn the_label_tells_which_microphone_is_in_use() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    assert_eq!(service.device_label(), "webcam", "the device list is not known yet");
    assert_eq!(service.devices().unwrap().len(), 2);
    assert_eq!(service.device_label(), "Webcam · MME");

    stage.fail(WEBCAM, Action::Open, "busy");
    service.start().unwrap();
    assert_eq!(service.device_label(), "Built-in · MME", "the webcam has been replaced");
    service.set_device(DeviceReference::parse("webcam")).unwrap();
    assert_eq!(service.device_label(), "Built-in · MME", "nothing has changed");
    service.set_device(DeviceReference::parse("headset")).unwrap();
    assert_eq!(service.device_label(), "headset");
}

#[test]
fn a_failed_start_leaves_no_label_behind() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    stage.fail(WEBCAM, Action::Open, "busy");
    service.warm_up().unwrap();
    assert_eq!(service.device_label(), "Built-in · MME");

    stage.fail(BUILT_IN, Action::Open, "busy, too");
    stage.kill_stream();
    assert_eq!(service.start(), Err(StartError::Failed("busy, too".to_owned())));
    assert_eq!(service.device_label(), "Webcam · MME");
}

#[test]
fn a_call_waits_no_longer_than_its_limit() {
    let stage = Stage::with_webcam();
    let mut service = service_on(&stage);
    stage.hang(WEBCAM);
    service.limits.warm_up = BRIEF;
    service.limits.start = BRIEF;
    assert_eq!(service.warm_up(), Err(StartError::TimedOut));
    assert_eq!(service.start(), Err(StartError::TimedOut));

    stage.release(WEBCAM);
    service.limits.start = PATIENCE;
    assert_eq!(service.start().unwrap().label, "Webcam · MME");
}

#[test]
fn a_thread_that_hangs_is_replaced_and_closes_its_microphone_later() {
    let stage = Stage::with_webcam();
    let service = service_on_hanging_webcam(&stage);
    thread::scope(|scope| {
        lose_thread(scope, &service, &stage);
        service.set_device(DeviceReference::parse("built-in")).unwrap();
        assert_eq!(service.start().unwrap().label, "Built-in · MME");
        let capture = stage.latest_capture();
        stage.take_events();

        stage.release(WEBCAM);
        let line = "AUDIO_INPUT  | opened input [3] Webcam · MME (candidate 1/2 for 'webcam')";
        let late = [
            Event::Starting(WEBCAM),
            logged(Severity::Info, line),
            Event::Stopping(WEBCAM),
            Event::Closing(WEBCAM),
            Event::Disconnected,
        ];
        assert_eq!(stage.events_until(&Event::Disconnected), late);
        capture.receive(&[0.5; 4], false, Instant::now());
        assert_eq!(service.stop().unwrap().unwrap().samples, [0.5; 4]);
    });
}

#[test]
fn a_thread_that_has_been_given_up_tries_no_other_microphone() {
    let stage = Stage::with_webcam();
    let service = service_on_hanging_webcam(&stage);
    stage.fail(WEBCAM, Action::Open, "unplugged");
    thread::scope(|scope| {
        lose_thread(scope, &service, &stage);
        stage.release(WEBCAM);
        let line = "AUDIO_WARN   | input [3] Webcam · MME did not open: unplugged";
        let late = [logged(Severity::Warning, line), Event::Disconnected];
        assert_eq!(stage.events_until(&Event::Disconnected), late);
    });
}

#[test]
fn a_driver_that_always_hangs_gets_only_a_few_threads() {
    let stage = Stage::with_webcam();
    let service = service_on_hanging_webcam(&stage);
    thread::scope(|scope| {
        for _ in 0..MAX_DISMISSED_THREADS {
            lose_thread(scope, &service, &stage);
        }
        let reason = "the audio driver does not answer".to_owned();
        assert_eq!(service.start(), Err(StartError::Failed(reason)));
        assert_eq!(stage.take_events(), []);
        stage.release(WEBCAM);
    });
    for thread in &lock(&service.state).dismissed {
        assert!(thread.wait(PATIENCE));
    }
    assert_eq!(service.start().unwrap().label, "Webcam · MME");
}

#[test]
fn choosing_a_microphone_does_not_wait_for_the_driver() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    stage.hang(WEBCAM);
    thread::scope(|scope| {
        let start = scope.spawn(|| service.start());
        stage.events_until(&OPENING_WEBCAM);
        service.set_device(DeviceReference::parse("built-in")).unwrap();
        assert_eq!(service.device_label(), "Built-in · MME");
        stage.release(WEBCAM);
        assert_eq!(start.join().unwrap().unwrap().label, "Webcam · MME");
    });
    assert_eq!(service.device_label(), "Built-in · MME");
    stage.play(&[0.5], false);
    assert!(service.stop().unwrap().unwrap().input.starts_with("Webcam"));
    assert_eq!(service.start().unwrap().label, "Built-in · MME");
}

#[test]
fn a_crashed_thread_is_replaced() {
    let stage = Stage::with_webcam();
    let mut service = service_on(&stage);
    let connect = Arc::clone(&service.ports.connect);
    let has_crashed = AtomicBool::new(false);
    service.ports.connect = Arc::new(move || {
        assert!(has_crashed.swap(true, Ordering::Relaxed), "the first connection crashes");
        connect()
    });
    let reason = "the audio thread has ended without an answer".to_owned();
    assert_eq!(service.start(), Err(StartError::Failed(reason)));
    assert_eq!(service.start().unwrap().label, "Webcam · MME");
}

#[test]
fn closing_ends_the_recording_and_is_final() {
    let stage = Stage::with_webcam();
    let service = service_on(&stage);
    service.start().unwrap();
    stage.take_events();
    service.close();
    assert_eq!(stage.take_events(), [Event::Stopping(WEBCAM), Event::Closing(WEBCAM), Event::Disconnected]);

    let refused = Err(StartError::Failed("the audio service has been closed".to_owned()));
    assert_eq!(service.start(), refused);
    assert_eq!(service.warm_up(), refused);
    assert!(service.stop().is_err());
    assert!(service.devices().is_err());
    service.close();
    assert_eq!(stage.take_events(), []);
}

#[test]
fn closing_does_not_wait_for_a_driver_that_hangs() {
    let stage = Stage::with_webcam();
    let mut service = service_on(&stage);
    service.limits.close = BRIEF;
    stage.hang(WEBCAM);
    thread::scope(|scope| {
        scope.spawn(|| service.start());
        stage.events_until(&OPENING_WEBCAM);
        service.close();
        let line = "AUDIO_WARN   | stream close failed: the audio driver does not answer";
        assert_eq!(stage.take_events(), [logged(Severity::Warning, line)]);
        stage.release(WEBCAM);
    });
    let late = stage.events_until(&Event::Disconnected);
    assert!(late.contains(&Event::Closing(WEBCAM)), "{late:?}");
}
