//! Panics belong into the log: nobody sees the error output of a program without a console.

use std::backtrace::Backtrace;
use std::panic;
use std::sync::Arc;
use std::thread;

use tool_core::activity_log::{ActivityLog, Severity};
use tool_os::error_output;

/// What was called after this function belongs to the report and not to its reason.
const BEGINNING_OF_REPORT: &str = "__rust_end_short_backtrace";

/// Writes every panic of every thread to the log and to the error output.
pub fn log_panics(log: Arc<dyn ActivityLog>) {
    panic::set_hook(Box::new(move |panic| {
        let backtrace = Backtrace::force_capture().to_string();
        let report = format!("{panic}\n{}", calls(&backtrace));
        let record = record(thread::current().name(), &report);
        log.write(Severity::Critical, &record);
        error_output::write_line(&record);
    }));
}

/// The calls that have led to the panic, the last one first.
fn calls(backtrace: &str) -> &str {
    let without_report =
        backtrace.split_once(BEGINNING_OF_REPORT).and_then(|(_, calls)| calls.split_once('\n'));
    without_report.map_or(backtrace, |(_, calls)| calls)
}

fn record(thread: Option<&str>, report: &str) -> String {
    match thread {
        Some("main") => format!("UNCAUGHT     | main thread\n{report}"),
        thread => format!("UNCAUGHT     | thread={}\n{report}", thread.unwrap_or("?")),
    }
}

#[cfg(test)]
mod tests {
    use tool_fixtures::load;

    use super::*;

    /// How a thread is called here that is described like this in the recorded cases.
    fn thread_name(place: &str) -> Option<&'static str> {
        match place {
            "main thread" => Some("main"),
            "worker thread" => Some("audio-warmup"),
            "worker thread without a thread object" => None,
            place => panic!("unknown place: {place}"),
        }
    }

    #[test]
    fn the_log_names_the_thread() {
        let mut lines = 0;
        for case in load(env!("CARGO_MANIFEST_DIR"), "exception_hooks") {
            let thread = thread_name(case.input["where"].as_str().unwrap());
            for line in case.output["log"].as_array().unwrap() {
                let expected = line["message"].as_str().unwrap();
                let (_, report) = expected.split_once('\n').unwrap();
                assert_eq!(record(thread, report), expected, "{}", case.input);
                assert_eq!(line["level"], "CRITICAL", "{}", case.input);
                lines += 1;
            }
        }
        assert_ne!(lines, 0);
    }
}
