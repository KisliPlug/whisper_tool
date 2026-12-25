//! Test programs that start themselves a second time, as the program with which the tested code talks.
//!
//! The usual test harness would refuse the command line of that program. So these tests have a `main` of their
//! own, and `harness = false` in the manifest.

use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{env, panic, thread};

/// A name for the command line and for messages, and the test.
pub type Test = (&'static str, fn());

/// Tells the processes that they have been started by the tests. If the command line decided about it, a
/// mistake there would let every process run the tests again and start more processes without end.
const MARK: &str = "TOOL_STARTED_BY_A_TEST";

/// Longer than any test needs on a busy computer. A test that hangs shall be named before somebody
/// loses patience and ends the whole program.
const LIMIT: Duration = Duration::from_secs(200);

/// Runs the tests, and `play` in every process that they start.
///
/// # Panics
///
/// When a test cannot be started: a test that has not run must not pass.
pub fn run(tests: &[Test], play: impl FnOnce()) -> ExitCode {
    if env::var_os(MARK).is_some() {
        play();
        return ExitCode::SUCCESS;
    }
    // SAFETY: no other thread is there yet that could use the variables.
    unsafe { env::set_var(MARK, "1") };
    run_together(tests)
}

/// Most of the tests wait for something, so all run at the same time. Takes parts of their names from the
/// command line, like the usual harness.
fn run_together(tests: &[Test]) -> ExitCode {
    let filters: Vec<String> = env::args().skip(1).filter(|argument| !argument.starts_with('-')).collect();
    let is_wanted = |name: &str| filters.is_empty() || filters.iter().any(|filter| name.contains(filter));
    let (sender, results) = mpsc::channel();
    let mut unfinished = Vec::new();
    for &(name, test) in tests.iter().filter(|(name, _)| is_wanted(name)) {
        let sender = sender.clone();
        let run = move || sender.send((name, panic::catch_unwind(test).is_ok()));
        let started = thread::Builder::new().name(name.to_owned()).spawn(run);
        started.unwrap_or_else(|error| panic!("{name} cannot be started: {error}"));
        unfinished.push(name);
    }
    // The last test hangs up.
    drop(sender);

    let (start, count) = (Instant::now(), unfinished.len());
    let mut failed = Vec::new();
    while let Ok((name, passed)) = results.recv_timeout(LIMIT.saturating_sub(start.elapsed())) {
        unfinished.retain(|other| *other != name);
        if !passed {
            failed.push(name);
        }
    }
    for name in &unfinished {
        println!("{name} has not finished");
    }
    failed.append(&mut unfinished);
    println!("{count} tests, failed: {failed:?}");
    if failed.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
