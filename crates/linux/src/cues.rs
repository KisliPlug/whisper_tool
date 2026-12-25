//! Plays the cues through the sound server.

use std::io::{self, Write};
use std::sync::Arc;
use std::time::Duration;

use tool_core::cue::{Cue, CuePlayer, Tone};
use tool_os::command::{CommandRunner, SystemCommands};
use tool_os::worker::Worker;

use crate::tones::{SAMPLE_RATE, synthesize};
use crate::tool_call::{ToolCall, try_in_turn};

/// The longest cue takes 0.2 s. A sound server that hangs must not hold back the next one for long.
const PLAYER_LIMIT: Duration = Duration::from_secs(3);

/// Plays one cue after another on a thread of its own. The end of the program does not wait for it.
pub struct CueThread {
    worker: Worker<Cue>,
}

impl CueThread {
    pub fn start() -> io::Result<Self> {
        Self::with_commands(Arc::new(SystemCommands), ring_terminal_bell)
    }

    /// `ring_bell` is called when a cue cannot be played.
    pub fn with_commands(
        commands: Arc<dyn CommandRunner>,
        ring_bell: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let worker = Worker::start("cues", Duration::ZERO, move |cue: Cue| {
            if !play(&*commands, cue.tones()) {
                ring_bell();
            }
        })?;
        Ok(Self { worker })
    }
}

impl CuePlayer for CueThread {
    fn play(&self, cue: Cue) {
        self.worker.hand_over(cue);
    }
}

/// Returns after the last beep, and whether it could be heard.
fn play(commands: &dyn CommandRunner, tones: &[Tone]) -> bool {
    let samples: Vec<u8> = synthesize(tones).into_iter().flat_map(f32::to_le_bytes).collect();
    let rate = SAMPLE_RATE.to_string();
    // The first one is for PulseAudio and PipeWire, the second one for ALSA.
    let players = [
        ToolCall {
            program: "pacat",
            arguments: &["--playback", "--format", "float32le", "--rate", &rate, "--channels", "1"],
            timeout: PLAYER_LIMIT,
        },
        ToolCall {
            program: "aplay",
            arguments: &["-q", "-t", "raw", "-f", "FLOAT_LE", "-r", &rate, "-c", "1"],
            timeout: PLAYER_LIMIT,
        },
    ];
    try_in_turn(commands, &players, |player| player.feed(commands, &samples)).succeeded
}

fn ring_terminal_bell() {
    let mut terminal = io::stdout();
    // The last resort. Without a terminal there is nothing left to try.
    let _ = terminal.write_all(b"\x07").and_then(|()| terminal.flush());
}
