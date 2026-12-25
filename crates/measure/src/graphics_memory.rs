//! How much memory of the graphics card a measurement needs.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tool_os::command::find_program;

/// How long the memory is watched before the measurement begins.
const QUIET_TIME: Duration = Duration::from_secs(2);

/// Of the whole card, so other programs are in it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GraphicsMemory {
    pub before_mib: u32,
    pub peak_mib: u32,
}

/// Watches the memory from [`Watch::start`] to [`Watch::finish`].
pub struct Watch {
    monitor: Child,
    /// MiB in use, ten times in a second.
    samples: Receiver<u32>,
    before_mib: u32,
}

impl Watch {
    /// Takes two seconds. `None` without a graphics card by NVIDIA.
    pub fn start() -> Option<Self> {
        let mut monitor = Command::new(find_program("nvidia-smi")?)
            .args(["-i", "0", "--query-gpu=memory.used", "--format=csv,noheader,nounits", "--loop-ms=100"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let output = BufReader::new(monitor.stdout.take()?);
        let (sender, samples) = mpsc::channel();
        thread::spawn(move || {
            let lines = output.lines().map_while(Result::ok);
            // It fails when nobody needs the values any more.
            let _ =
                lines.filter_map(|line| line.trim().parse().ok()).try_for_each(|value| sender.send(value));
        });
        let mut watch = Self { monitor, samples, before_mib: 0 };
        thread::sleep(QUIET_TIME);
        watch.before_mib = median(watch.samples.try_iter().collect())?;
        Some(watch)
    }

    pub fn finish(mut self) -> GraphicsMemory {
        self.end_monitor();
        // The end of the monitor ends the values.
        let peak = self.samples.iter().max();
        GraphicsMemory { before_mib: self.before_mib, peak_mib: peak.unwrap_or(self.before_mib) }
    }

    fn end_monitor(&mut self) {
        // Both fail only when it has ended by itself.
        let _ = self.monitor.kill();
        let _ = self.monitor.wait();
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.end_monitor();
    }
}

fn median(mut values: Vec<u32>) -> Option<u32> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}
