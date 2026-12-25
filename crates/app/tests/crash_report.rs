//! What stays of a program that has crashed. The report counts for the whole process, so this test has one of
//! its own.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::sync::{Arc, Mutex};
use std::thread;

use tool_core::activity_log::{ActivityLog, Severity};
use whisper_tool::runtime::log_panics;

#[derive(Default)]
struct Lines(Mutex<Vec<(Severity, String)>>);

impl ActivityLog for Lines {
    fn write(&self, severity: Severity, line: &str) {
        self.0.lock().unwrap().push((severity, line.to_owned()));
    }
}

#[inline(never)]
fn a_function_with_a_mistake(numbers: &[u32]) -> u32 {
    numbers[3]
}

#[test]
fn a_crash_report_names_the_calls_that_have_led_to_it() {
    let log = Arc::new(Lines::default());
    log_panics(log.clone());
    let work = || a_function_with_a_mistake(&[1, 2, 3]);
    let crashed = thread::Builder::new().name("work".to_owned()).spawn(work).unwrap();
    assert!(crashed.join().is_err());

    // A failed assertion is logged too, so the list must not stay locked.
    let lines = log.0.lock().unwrap().clone();
    let [(severity, report)] = &lines[..] else { panic!("{lines:?}") };
    assert_eq!(*severity, Severity::Critical);
    assert!(report.starts_with("UNCAUGHT     | thread=work\npanicked at "), "{report}");
    assert!(report.contains("index out of bounds: the len is 3 but the index is 3"), "{report}");
    assert!(report.contains("a_function_with_a_mistake"), "{report}");
    assert!(!report.contains("panic_log"), "the report does not begin with itself: {report}");
}
