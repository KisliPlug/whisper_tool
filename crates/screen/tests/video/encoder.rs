use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::process::{self, Command};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use tool_core::stop_switch::StopSwitch;
use tool_screen::video::encoder_process::EncoderProcess;

/// Environment variables for [`fake_encoder`].
const BEHAVIOR: &str = "FAKE_ENCODER";
const LOCKED_FILE: &str = "FAKE_ENCODER_LOCKS";

/// Only a test that hangs waits for so long.
const LIMIT: Duration = Duration::from_secs(60);

/// This test program, started once more. It runs only [`fake_encoder`], which behaves as the text says.
fn command(behavior: &str) -> Command {
    let mut command = Command::new(env::current_exe().expect("a test program"));
    command
        .args(["--exact", "video::encoder::fake_encoder", "--ignored", "--nocapture"])
        .env(BEHAVIOR, behavior);
    command
}

#[test]
#[ignore = "is started by the other tests"]
fn fake_encoder() {
    let read_everything = || io::copy(&mut io::stdin(), &mut io::sink()).unwrap();
    match env::var(BEHAVIOR).unwrap_or_default().as_str() {
        "expects five bytes" => process::exit(i32::from(read_everything() != 5)),
        "fails at the end" => {
            read_everything();
            eprintln!("[libx264 @ 0000]   no space\n  left  ");
            process::exit(3);
        }
        "talks too much" => {
            for _ in 0..10_000 {
                eprintln!("the same message again and again");
            }
            process::exit(1);
        }
        "ends at once" => process::exit(4),
        "never ends" => sleep_forever(),
        "locks a file" => {
            let file = File::open(env::var_os(LOCKED_FILE).unwrap()).unwrap();
            file.lock().unwrap();
            sleep_forever();
        }
        _ => {}
    }
}

fn sleep_forever() -> ! {
    loop {
        thread::park();
    }
}

#[test]
fn the_encoder_gets_everything_before_it_ends() {
    let mut encoder = EncoderProcess::start(command("expects five bytes"), &StopSwitch::new()).unwrap();
    encoder.input().write_all(b"abc").unwrap();
    encoder.input().write_all(b"de").unwrap();
    assert_eq!(encoder.finish(), Ok(()));
}

fn failure(behavior: &str) -> String {
    let encoder = EncoderProcess::start(command(behavior), &StopSwitch::new()).expect("a test program");
    encoder.finish().expect_err("a failure").to_string()
}

#[test]
fn a_failure_at_the_end_is_noticed() {
    let failure = failure("fails at the end");
    assert!(failure.starts_with("ffmpeg ended with exit"), "{failure}");
    assert!(failure.ends_with(": 3: [libx264 @ 0000] no space left"), "{failure}");
}

#[test]
fn a_failure_without_a_message_has_the_exit_code() {
    let failure = failure("ends at once");
    assert!(failure.ends_with(": 4"), "{failure}");
}

/// A program whose messages nobody reads would wait forever, and so would everybody who waits for it.
#[test]
fn many_messages_do_not_block_the_encoder() {
    let failure = failure("talks too much");
    assert!(failure.contains("the same message again and again"), "{failure}");
    assert!(failure.len() < 400, "{} characters", failure.len());
}

#[test]
fn a_stop_ends_the_encoder() {
    let stop = StopSwitch::new();
    let encoder = EncoderProcess::start(command("never ends"), &stop).unwrap();
    let (sender, finished) = mpsc::channel();
    thread::spawn(move || sender.send(encoder.finish()));
    stop.stop();
    assert!(finished.recv_timeout(LIMIT).expect("the end of the encoder").is_err());
}

/// Waits until the other program holds the lock of the file, or until it does not.
fn wait_for_lock(file: &File, is_locked: bool) {
    let deadline = Instant::now() + LIMIT;
    loop {
        let lock = file.try_lock();
        if lock.is_ok() {
            file.unlock().expect("a lock of this program");
        }
        if lock.is_err() == is_locked {
            return;
        }
        assert!(Instant::now() < deadline, "the lock has not changed");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_dropped_encoder_is_ended() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("lock");
    let file = File::create(&path).unwrap();
    let mut command = command("locks a file");
    command.env(LOCKED_FILE, &path);
    let encoder = EncoderProcess::start(command, &StopSwitch::new()).unwrap();
    wait_for_lock(&file, true);
    drop(encoder);
    wait_for_lock(&file, false);
}
