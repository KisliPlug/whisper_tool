use tool_fixtures::Case;

use super::*;
use crate::fixtures::replay;
use crate::stage::{Action, BUILT_IN, Event, Stage, WEBCAM, microphone};

const KEEPALIVE: Duration = Duration::from_secs(15);

fn recorder_for(device: &str, stage: &Stage) -> Recorder {
    let options = AudioOptions {
        device: DeviceReference::parse(device),
        sample_rate: 16_000,
        input_sample_rate: None,
        keepalive: KEEPALIVE,
    };
    Recorder::new(options, stage.ports(), StopSwitch::new())
}

/// For tests in which time plays no role.
fn open(recorder: &mut Recorder) -> Result<InputInfo, String> {
    recorder.open(Instant::now())
}

fn warnings(events: Vec<Event>) -> Vec<String> {
    let text = |event| match event {
        Event::Logged(Severity::Warning, line) => Some(line),
        _ => None,
    };
    events.into_iter().filter_map(text).collect()
}

#[test]
fn capture_rate_replays_recorded_cases() {
    replay("resolve_input_sample_rate", &[], |Case { index, input, output }| {
        let options = AudioOptions {
            device: DeviceReference::SystemDefault,
            sample_rate: input["sample_rate"].as_u64().unwrap() as u32,
            input_sample_rate: input["input_sample_rate"].as_u64().map(|rate| rate as u32),
            keepalive: KEEPALIVE,
        };
        let default_sample_rate = input["device_default_rate"].as_f64().unwrap_or_default();
        let device = InputDevice { default_sample_rate, ..microphone(BUILT_IN, "Built-in") };
        assert_eq!(capture_rate(&options, &device), output, "case {index}");
    });
}

#[test]
fn every_microphone_is_tried_before_the_recorder_gives_up() {
    let devices: Vec<_> = (0..6).map(|index| microphone(index, "Webcam")).collect();
    let stage = Stage::new(devices);
    for device in 0..6 {
        stage.fail(device, Action::Open, &format!("microphone {device} is busy"));
    }
    let mut recorder = recorder_for("webcam", &stage);
    assert_eq!(open(&mut recorder).unwrap_err(), "microphone 5 is busy");
    assert_eq!(warnings(stage.take_events()).len(), 6);

    stage.repair(5);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    let last = warnings(stage.take_events()).pop().unwrap();
    assert_eq!(last, "AUDIO_INPUT  | opened input [5] Webcam · MME (candidate 6/6 for 'webcam')");
}

#[test]
fn a_replacement_for_a_missing_microphone_is_a_warning() {
    let stage = Stage::with_webcam();
    open(&mut recorder_for("headset", &stage)).unwrap();
    let line = "AUDIO_INPUT  | opened input [1] Built-in · MME (candidate 1/2 for 'headset')";
    assert_eq!(warnings(stage.take_events()), [line]);
}

#[test]
fn the_system_default_is_no_replacement_for_who_asks_for_it() {
    let stage = Stage::with_webcam();
    open(&mut recorder_for("default", &stage)).unwrap();
    let line = "AUDIO_INPUT  | opened input [1] Built-in · MME (candidate 1/2 for None)";
    assert!(stage.take_events().contains(&Event::Logged(Severity::Info, line.to_owned())));
}

#[test]
fn a_switch_waits_for_the_end_of_the_recording() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    let now = Instant::now();
    open(&mut recorder).unwrap();
    recorder.record();
    stage.play(&[0.5; 480], false);
    stage.take_events();

    recorder.set_device(DeviceReference::parse("built-in"));
    recorder.settle(now);
    assert_eq!(stage.take_events(), []);
    stage.play(&[0.5; 480], false);
    let recording = recorder.take_recording().unwrap();
    assert_eq!(recording.samples, [0.5; 320]);
    assert_eq!(recording.input, "Webcam · MME | in=1 default_sr=48000 capture_sr=48000 output_sr=16000");

    recorder.settle(now);
    assert_eq!(stage.take_events(), [Event::Stopping(WEBCAM), Event::Closing(WEBCAM)]);
    assert_eq!(open(&mut recorder).unwrap().label, "Built-in · MME");
}

#[test]
fn the_idle_time_begins_after_the_latest_use() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    let begin = Instant::now();
    let after = |seconds| begin + Duration::from_secs(seconds);
    recorder.open(begin).unwrap();
    recorder.settle(begin);
    assert_eq!(recorder.idle_deadline(), Some(after(15)));

    stage.latest_capture().receive(&[0.0], false, after(14));
    recorder.open(after(14)).unwrap();
    recorder.record();
    recorder.settle(after(14));
    stage.take_events();
    recorder.close_if_idle(after(600));
    assert_eq!(stage.take_events(), [], "a long recording is not cut");

    recorder.take_recording();
    recorder.settle(after(600));
    recorder.close_if_idle(after(614));
    assert_eq!(stage.take_events(), []);
    recorder.close_if_idle(after(615));
    assert_eq!(stage.take_events(), [Event::Stopping(WEBCAM), Event::Closing(WEBCAM)]);
}

#[test]
fn a_microphone_that_delivers_nothing_any_more_is_opened_again() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    let begin = Instant::now();
    let after = |seconds| begin + Duration::from_secs(seconds);
    recorder.open(begin).unwrap();
    stage.latest_capture().receive(&[0.0], false, after(1));
    stage.take_events();
    recorder.open(after(2)).unwrap();
    assert_eq!(stage.take_events(), []);

    // A headset without a connection. Its driver goes on as if nothing had happened.
    recorder.open(after(3)).unwrap();
    let again = [
        Event::Stopping(WEBCAM),
        Event::Closing(WEBCAM),
        Event::Opening(WEBCAM, 48_000),
        Event::Starting(WEBCAM),
    ];
    assert_eq!(stage.take_events()[..4], again);

    recorder.record();
    recorder.open(after(60)).unwrap();
    assert_eq!(stage.take_events(), [], "a recording is left alone");
    assert!(recorder.take_recording().is_none());
    recorder.devices(after(60)).unwrap();
    let order = [Event::Stopping(WEBCAM), Event::Closing(WEBCAM), Event::Disconnected, Event::Connected];
    assert_eq!(stage.take_events(), order);
}

#[test]
fn an_endless_idle_time_is_possible() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    recorder.options.keepalive = Duration::MAX;
    open(&mut recorder).unwrap();
    recorder.settle(Instant::now());
    assert_eq!(recorder.idle_deadline(), None);
    assert!(recorder.good_microphone(Instant::now()).is_some());
}

#[test]
fn lost_sound_is_logged_once_for_each_recording() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    open(&mut recorder).unwrap();
    stage.take_events();
    stage.play(&[0.5; 4], true);
    for _ in 0..2 {
        recorder.record();
        stage.play(&[0.5; 4], true);
        stage.play(&[0.5; 4], true);
        assert!(recorder.take_recording().is_some());
        assert_eq!(warnings(stage.take_events()), ["AUDIO_STATUS | input overflow"]);
    }
    recorder.record();
    stage.play(&[0.5; 4], false);
    recorder.take_recording();
    assert_eq!(stage.take_events(), []);
}

#[test]
fn a_microphone_that_is_plugged_in_later_is_found() {
    let stage = Stage::default();
    let mut recorder = recorder_for("webcam", &stage);
    assert_eq!(open(&mut recorder).unwrap_err(), "no microphone input devices are available");

    stage.replace_devices(vec![microphone(BUILT_IN, "Built-in")]);
    assert_eq!(open(&mut recorder).unwrap().label, "Built-in · MME");
    stage.take_events();

    stage.replace_devices(vec![microphone(BUILT_IN, "Built-in"), microphone(WEBCAM, "Webcam")]);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    let events = stage.take_events();
    let order = [
        Event::Stopping(BUILT_IN),
        Event::Closing(BUILT_IN),
        Event::Disconnected,
        Event::Connected,
        Event::Opening(WEBCAM, 48_000),
    ];
    assert_eq!(events[..5], order);
}

#[test]
fn the_chosen_microphone_stays_open_when_another_one_comes() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    open(&mut recorder).unwrap();
    stage.take_events();

    let headset = microphone(5, "Headset");
    let devices = vec![microphone(BUILT_IN, "Built-in"), microphone(WEBCAM, "Webcam"), headset];
    stage.replace_devices(devices);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    assert_eq!(stage.take_events(), []);

    assert_eq!(recorder.devices(Instant::now()).unwrap().len(), 3);
    let order = [Event::Stopping(WEBCAM), Event::Closing(WEBCAM), Event::Disconnected, Event::Connected];
    assert_eq!(stage.take_events(), order, "who asks for the list wants the new one");
}

/// Every microphone exists once in each interface of Windows. The user has named the headset, not the interface.
#[test]
fn a_headset_that_opens_only_through_another_interface_is_the_chosen_one() {
    const THROUGH_DIRECT_SOUND: i64 = 7;
    let direct_sound = "Windows DirectSound".to_owned();
    let headset = [
        microphone(5, "Headset"),
        InputDevice { host_api: direct_sound, ..microphone(THROUGH_DIRECT_SOUND, "Headset") },
    ];
    let stage = Stage::new([&[microphone(BUILT_IN, "Built-in")], &headset[..]].concat());
    stage.fail(5, Action::Open, "busy");
    let mut recorder = recorder_for("headset", &stage);
    assert_eq!(open(&mut recorder).unwrap().label, "Headset · Windows DirectSound");
    stage.take_events();

    let webcam = microphone(WEBCAM, "Webcam");
    stage.replace_devices([&[microphone(BUILT_IN, "Built-in"), webcam], &headset[..]].concat());
    assert_eq!(open(&mut recorder).unwrap().label, "Headset · Windows DirectSound");
    assert_eq!(
        stage.take_events(),
        [],
        "a spare would be closed now, and looking for a better one takes seconds"
    );
}

#[test]
fn who_follows_the_system_keeps_a_spare_until_another_microphone_connects() {
    let stage = Stage::with_webcam();
    stage.fail(BUILT_IN, Action::Open, "busy");
    let mut recorder = recorder_for("default", &stage);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    stage.repair(BUILT_IN);
    stage.take_events();
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    assert_eq!(stage.take_events(), [], "nobody tells the recorder that the default would open now");

    let devices = [(BUILT_IN, "Built-in"), (WEBCAM, "Webcam"), (5, "Headset")];
    stage.replace_devices(devices.map(|(index, name)| microphone(index, name)).into());
    assert_eq!(open(&mut recorder).unwrap().label, "Built-in · MME");
    assert_eq!(stage.take_events()[..2], [Event::Stopping(WEBCAM), Event::Closing(WEBCAM)]);
}

#[test]
fn a_number_can_mean_another_microphone_later() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("3", &stage);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    stage.replace_devices(vec![microphone(BUILT_IN, "Built-in"), microphone(WEBCAM, "Headset")]);
    assert_eq!(open(&mut recorder).unwrap().label, "Headset · MME");
}

#[test]
fn a_recording_goes_on_when_microphones_come_or_go() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    open(&mut recorder).unwrap();
    recorder.record();
    stage.play(&[0.5; 6], false);
    stage.take_events();

    stage.replace_devices(vec![microphone(BUILT_IN, "Built-in")]);
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
    assert_eq!(recorder.devices(Instant::now()).unwrap().len(), 2);
    assert_eq!(stage.take_events(), []);
    assert_eq!(recorder.take_recording().unwrap().samples, [0.5; 2]);
}

#[test]
fn a_refused_connection_is_tried_again() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    stage.refuse_connection("no sound system");
    assert_eq!(open(&mut recorder).unwrap_err(), "no sound system");
    stage.refuse_connection("no sound system");
    assert_eq!(recorder.devices(Instant::now()).unwrap_err(), "no sound system");
    assert_eq!(open(&mut recorder).unwrap().label, "Webcam · MME");
}

#[test]
fn asking_for_the_devices_reads_the_list_again() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    recorder.devices(Instant::now()).unwrap();
    assert_eq!(recorder.devices(Instant::now()).unwrap().len(), 2);
    assert_eq!(stage.take_events(), [Event::Connected, Event::Disconnected, Event::Connected]);

    open(&mut recorder).unwrap();
    stage.take_events();
    recorder.devices(Instant::now()).unwrap();
    assert_eq!(stage.take_events(), [], "the list is still right, and the microphone stays open");

    stage.replace_devices(vec![microphone(BUILT_IN, "Built-in")]);
    assert_eq!(recorder.devices(Instant::now()).unwrap().len(), 1);
    let order = [Event::Stopping(WEBCAM), Event::Closing(WEBCAM), Event::Disconnected, Event::Connected];
    assert_eq!(stage.take_events(), order);
}

#[test]
fn a_dismissed_recorder_opens_no_further_microphone() {
    let stage = Stage::with_webcam();
    let mut recorder = recorder_for("webcam", &stage);
    recorder.dismissal.stop();
    assert!(open(&mut recorder).is_err());
    assert_eq!(stage.take_events(), [Event::Connected]);
}
