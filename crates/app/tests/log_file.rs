//! `activity.log` and `whisper-tray.log`, byte by byte.

use std::fs;
use std::sync::Arc;
use std::thread;

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clock::{LocalTime, WallClock};
use whisper_tool::log_file::{ActivityLogFile, TrayLog};

/// Recorded cases about things that do not exist any more.
const NOT_APPLICABLE: &[(usize, &str)] = &[
    (4, "nothing is less serious than INFO"),
    (12, "an error stands in the line itself, not in a call stack below it"),
    (13, "the log is created once, so nobody has to find the existing one"),
];

/// The time of all recorded lines.
struct FixedClock;

impl WallClock for FixedClock {
    fn now(&self) -> LocalTime {
        LocalTime { year: 2026, month: 11, day: 5, hour: 9, minute: 5, second: 7, microsecond: 987_654 }
    }
}

/// The recorded bytes, with the line breaks of this system.
fn with_line_breaks(windows_text: &str) -> String {
    if cfg!(windows) { windows_text.to_owned() } else { windows_text.replace("\r\n", "\n") }
}

#[test]
fn recorded_lines_have_the_same_bytes() {
    let folder = tempfile::tempdir().unwrap();
    for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "activity_log_format") {
        if NOT_APPLICABLE.iter().any(|(index, _)| *index == case.index) {
            continue;
        }
        let severity = match case.input["level"].as_str().unwrap() {
            "INFO" => Severity::Info,
            "WARNING" => Severity::Warning,
            "ERROR" => Severity::Error,
            "CRITICAL" => Severity::Critical,
            other => panic!("case {}: level {other}", case.index),
        };
        let path = folder.path().join(format!("{}.log", case.index));
        let log = ActivityLogFile::create(&path, Arc::new(FixedClock)).unwrap();
        log.write(severity, case.input["message"].as_str().unwrap());
        let expected = with_line_breaks(case.output["bytes_as_utf8_text"].as_str().unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), expected, "case {}", case.index);
    }
}

#[test]
fn a_log_continues_where_it_ended() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("records").join("deeper").join("activity.log");
    for text in ["first", "second"] {
        ActivityLogFile::create(&path, Arc::new(FixedClock)).unwrap().info(text);
    }
    let expected = "2026-11-05 09:05:07 | INFO  | first\r\n2026-11-05 09:05:07 | INFO  | second\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), with_line_breaks(expected));
}

/// After a restart, the old copy of the program is still there for a while.
#[test]
fn two_copies_of_the_program_write_into_one_log() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("activity.log");
    let [old, new] = [(); 2].map(|()| ActivityLogFile::create(&path, Arc::new(FixedClock)).unwrap());
    old.info("first");
    new.info("second");
    old.info("third");
    let written = fs::read_to_string(&path).unwrap();
    let texts: Vec<&str> = written.lines().map(|line| line.rsplit(' ').next().unwrap()).collect();
    assert_eq!(texts, ["first", "second", "third"]);
}

#[cfg(windows)]
#[test]
fn nobody_can_remove_a_log_in_use() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("activity.log");
    let log = ActivityLogFile::create(&path, Arc::new(FixedClock)).unwrap();
    assert!(fs::remove_file(&path).is_err());
    assert!(fs::rename(&path, folder.path().join("other.log")).is_err());
    log.info("kept");
    assert!(fs::read_to_string(&path).unwrap().ends_with("| kept\r\n"));
}

#[test]
fn a_folder_that_cannot_be_created_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(ActivityLogFile::create(&file.join("activity.log"), Arc::new(FixedClock)).is_err());
}

#[test]
fn threads_do_not_mix_their_lines() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("activity.log");
    let log = ActivityLogFile::create(&path, Arc::new(FixedClock)).unwrap();
    let texts: Vec<String> = ('a'..='h').map(|letter| letter.to_string().repeat(500)).collect();
    thread::scope(|scope| {
        for text in &texts {
            scope.spawn(|| (0..100).for_each(|_| log.info(text)));
        }
    });
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written.lines().count(), 800);
    for line in written.lines() {
        let text = line.strip_prefix("2026-11-05 09:05:07 | INFO  | ").unwrap();
        assert!(texts.iter().any(|expected| expected == text), "{text}");
    }
}

#[test]
fn the_tray_log_is_marked_as_unicode_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("logs").join("whisper-tray.log");
    for text in ["started", "остановлен"] {
        TrayLog::create(&path, Arc::new(FixedClock)).unwrap().line(text);
    }
    let expected = "\u{feff}[2026-11-05 09:05:07] started\r\n[2026-11-05 09:05:07] остановлен\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), with_line_breaks(expected));
}
