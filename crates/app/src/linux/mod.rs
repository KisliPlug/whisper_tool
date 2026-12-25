//! The program on Linux: one copy that gets its keys from the compositor.

mod desktop;
mod no_tray;

use std::ffi::c_int;
use std::fs;
use std::io;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use tool_linux::trigger::InstanceLock;
use tool_linux::{CueThread, NoIndicator};
use whisper_tool::runtime::{self, AfterFailedStart, Runtime, StopReason};

use crate::launch::{Place, Surface, Task, failed};
use crate::print::{ErrorOutput, print_error};
use no_tray::NoTray;

pub(crate) use desktop::Desktop;

/// Returns the exit code.
pub(crate) fn run(place: Place, patience: Option<Duration>) -> Result<u8, String> {
    // Only the tray menu can restart the program, so no other copy is about to end.
    let instance = InstanceLock::acquire().map_err(|error| error.to_string())?;
    // `run.sh` and the services of the system keep the error output as the log of the program.
    let task = Task::new(place, Arc::new(ErrorOutput), patience.is_some());
    let (requests, inbox) = runtime::inbox();
    let stop = move || requests.stop(StopReason::Interrupted);
    fs::read_to_string("/proc/self/status")
        .and_then(|status| stop_on_signals(&stop_signals(&status), stop))
        .map_err(failed("The signals to stop cannot be caught"))?;
    let cues = CueThread::start().map_err(failed("The thread for the sounds cannot start"))?;
    let surface = Surface {
        notifier: Arc::from(tool_linux::notifier(Arc::clone(&task.log))),
        cues: Arc::new(cues),
        indicator: Arc::new(NoIndicator),
        tray: Arc::new(NoTray),
    };
    let desktop = Desktop { instance: Arc::new(instance) };
    Ok(Runtime::start(task.into_parts(surface, desktop, AfterFailedStart::Exit), inbox).run())
}

/// `Ctrl+C`, `run.sh stop`, the end of the session and the end of the terminal.
///
/// `status` is the text of `/proc/self/status`.
fn stop_signals(status: &str) -> Vec<c_int> {
    let mut signals = vec![SIGINT, SIGTERM];
    // `nohup` lets the program outlive its terminal. For that it has this signal ignored from the start.
    if !is_ignored(SIGHUP, status) {
        signals.push(SIGHUP);
    }
    signals
}

fn is_ignored(signal: c_int, status: &str) -> bool {
    let mask = status.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let mask = mask.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok());
    // The lowest bit stands for signal 1.
    mask.is_some_and(|mask| mask & (1 << (signal - 1)) != 0)
}

/// `stop` is called for every signal that arrives.
fn stop_on_signals(signals: &[c_int], stop: impl Fn() + Send + 'static) -> io::Result<()> {
    let mut signals = Signals::new(signals)?;
    let wait = move || {
        for _ in signals.forever() {
            stop();
        }
    };
    thread::Builder::new().name("signals".to_owned()).spawn(wait).map(drop)
}

pub(crate) fn report_failure(reason: &str) {
    print_error(reason);
}

/// Every program has one here.
pub(crate) fn use_console() {}

/// For example `Linux-6.17.2-arch1-1`.
pub(crate) fn system_name() -> String {
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("Linux-{}", release.trim_end()).trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use signal_hook::low_level::raise;

    use super::*;

    #[test]
    fn only_the_end_of_the_terminal_can_be_ignored() {
        let status =
            |ignored| format!("Name:\twhisper-tool\nSigIgn:\t{ignored}\nSigCgt:\t0000000000000001\n");
        assert_eq!(stop_signals(&status("0000000000001000")), [SIGINT, SIGTERM, SIGHUP]);
        assert_eq!(stop_signals(&status("0000000000001001")), [SIGINT, SIGTERM]);
        // A script has `Ctrl+C` ignored for what it starts in the background.
        assert_eq!(stop_signals(&status("0000000000001006")), [SIGINT, SIGTERM, SIGHUP]);
    }

    #[test]
    fn every_signal_stops_the_program() {
        let signals = [SIGINT, SIGTERM, SIGHUP];
        let (sender, stops) = mpsc::channel();
        stop_on_signals(&signals, move || sender.send(()).unwrap()).unwrap();
        for signal in signals {
            raise(signal).unwrap();
            assert_eq!(stops.recv_timeout(Duration::from_secs(60)), Ok(()), "signal {signal}");
        }
    }
}
