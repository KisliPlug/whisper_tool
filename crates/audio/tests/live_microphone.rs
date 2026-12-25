//! Real microphones, for a person who sits in front of them and speaks.
//!
//! `MICROPHONE` names the one to use. Without it the system default is used.

use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, thread};

use tool_audio::{AudioOptions, AudioService};
use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::audio_input::AudioInput;
use tool_core::device_reference::DeviceReference;

const KEEPALIVE: Duration = Duration::from_secs(3);

struct Terminal;

impl ActivityLog for Terminal {
    fn write(&self, severity: Severity, line: &str) {
        println!("{severity:?}: {line}");
    }
}

fn service() -> AudioService {
    let options = AudioOptions {
        device: DeviceReference::parse(&env::var("MICROPHONE").unwrap_or_default()),
        sample_rate: 16_000,
        input_sample_rate: None,
        keepalive: KEEPALIVE,
    };
    AudioService::new(options, Arc::default(), Arc::new(Terminal))
}

/// Shows how long a call takes.
fn timed<T>(name: &str, call: impl FnOnce() -> T) -> T {
    let begin = Instant::now();
    let result = call();
    println!("{name}: {:.0?}", begin.elapsed());
    result
}

#[test]
#[ignore = "needs a desktop"]
fn microphones_are_listed() {
    let service = service();
    let devices = timed("first list", || service.devices()).unwrap();
    for device in &devices {
        println!("{device:?}");
    }
    assert!(devices.iter().any(|device| device.is_default));
    assert_eq!(timed("list read again", || service.devices()).unwrap(), devices);
}

#[test]
#[ignore = "needs a desktop"]
fn two_seconds_of_speech_are_recorded() {
    let service = service();
    let info = timed("cold start", || service.start()).unwrap();
    println!("{}: speak now", info.label);
    thread::sleep(Duration::from_secs(2));
    let recording = timed("stop", || service.stop()).unwrap().unwrap();
    println!("{:.2} s, rms {:.6}, peak {:.6}", recording.duration_seconds(), recording.rms, recording.peak);
    println!("{}", recording.input);
    assert!((1.5..4.0).contains(&recording.duration_seconds()));
    assert!(!recording.is_silent());

    timed("warm start", || service.start()).unwrap();
    service.stop().unwrap();
    println!("the system shows that nobody records any more after {KEEPALIVE:?}");
    thread::sleep(KEEPALIVE * 2);
    timed("start after a pause", || service.start()).unwrap();
    timed("close", || service.close());
}
