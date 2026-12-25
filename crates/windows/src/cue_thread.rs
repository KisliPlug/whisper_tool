//! Beeps on a thread of their own, because a beep returns only when it is over.

use std::io;
use std::time::Duration;

use tool_core::cue::{Cue, CuePlayer, Tone};
use tool_os::worker::Worker;
use windows_sys::Win32::System::Diagnostics::Debug::Beep;

/// Plays one cue after another. The end of the program does not wait for it.
pub struct CueThread {
    worker: Worker<Cue>,
}

impl CueThread {
    pub fn start() -> io::Result<Self> {
        Self::with_beep(|tone| {
            // SAFETY: the call has no preconditions.
            unsafe { Beep(tone.hertz, tone.milliseconds) != 0 }
        })
    }

    /// `beep` returns after the tone, and whether it could be played.
    fn with_beep(beep: impl Fn(Tone) -> bool + Send + 'static) -> io::Result<Self> {
        let worker = Worker::start("cues", Duration::ZERO, move |cue: Cue| play_until_failure(cue, &beep))?;
        Ok(Self { worker })
    }
}

/// A cue only accompanies what the user sees anyway, so a missing sound is not worth a message.
fn play_until_failure(cue: Cue, beep: impl Fn(Tone) -> bool) {
    for tone in cue.tones() {
        if !beep(*tone) {
            return;
        }
    }
}

impl CuePlayer for CueThread {
    fn play(&self, cue: Cue) {
        self.worker.hand_over(cue);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use serde_json::{Value, json};

    use super::*;
    use crate::recorded_system::load;

    fn cue(name: &Value) -> Cue {
        match name.as_str().unwrap() {
            "voice_beep_start" => Cue::VoiceStart,
            "voice_beep_stop" => Cue::VoiceStop,
            "voice_beep_error" => Cue::VoiceError,
            "sound_video_start" => Cue::VideoStart,
            "sound_video_stop" => Cue::VideoStop,
            "sound_shutter" => Cue::Shutter,
            other => panic!("unknown cue {other}"),
        }
    }

    /// Returns the tones that were played until the player had nothing left to do.
    fn play(cues: &[Cue], can_be_heard: bool) -> Vec<Value> {
        let (report, tones) = mpsc::channel();
        let player = CueThread::with_beep(move |tone| {
            report.send(json!([tone.hertz, tone.milliseconds])).unwrap();
            can_be_heard
        });
        let player = player.unwrap();
        for cue in cues {
            player.play(*cue);
        }
        drop(player);
        tones.iter().collect()
    }

    #[test]
    fn cues_sound_as_recorded() {
        for case in load("beeps") {
            let tones = play(&[cue(&case.input["name"])], case.input["beep_fails"] == false);
            assert_eq!(Value::from(tones), case.output, "{}", case.input);
        }
    }

    #[test]
    fn cues_are_played_one_after_another() {
        let tones = play(&[Cue::VoiceStart, Cue::Shutter, Cue::VoiceStop], true);
        assert_eq!(tones, [json!([800, 150]), json!([1500, 40]), json!([400, 150])]);
    }

    #[test]
    fn a_panic_costs_only_its_own_cue() {
        let (report, tones) = mpsc::channel();
        let player = CueThread::with_beep(move |tone| {
            report.send(tone.hertz).unwrap();
            assert_ne!(tone.hertz, 800, "expected in this test");
            true
        });
        let player = player.unwrap();
        player.play(Cue::VoiceStart);
        player.play(Cue::VoiceStop);
        drop(player);
        assert_eq!(tones.iter().collect::<Vec<_>>(), [800, 400]);
    }

    #[test]
    fn nobody_waits_for_a_sound() {
        let (release, released) = mpsc::channel::<Tone>();
        let player = CueThread::with_beep(move |_| released.recv().is_ok()).unwrap();
        player.play(Cue::VoiceStart);
        player.play(Cue::VoiceStop);
        drop(player);
        // The sound is still not over.
        release.send(Tone { hertz: 0, milliseconds: 0 }).unwrap();
    }
}
