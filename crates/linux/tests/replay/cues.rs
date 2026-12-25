//! Cues through the players of the sound server.

use std::sync::Arc;

use tool_core::cue::{Cue, CuePlayer};
use tool_linux::CueThread;

use crate::replay::support::{
    Recorder, ScriptedTools, fails, from_base64, load, prints, programs, stuck_tools,
};

const CUES: [(&str, Cue); 6] = [
    ("voice_beep_start", Cue::VoiceStart),
    ("voice_beep_stop", Cue::VoiceStop),
    ("voice_beep_error", Cue::VoiceError),
    ("sound_video_start", Cue::VideoStart),
    ("sound_video_stop", Cue::VideoStop),
    ("sound_shutter", Cue::Shutter),
];

fn samples(bytes: &[u8]) -> Vec<f32> {
    let sample = |bytes: &[u8]| f32::from_le_bytes(bytes.try_into().expect("four bytes"));
    bytes.chunks(4).map(sample).collect()
}

/// The other recorded cases are beeps that belong to no cue.
#[test]
fn the_cues_sound_as_recorded() {
    let cases = load("beeps");
    for (name, cue) in CUES {
        let tools = ScriptedTools::new(&["pacat"], |_| prints(""));
        CueThread::with_commands(tools.clone(), || {}).unwrap().play(cue);
        let call = tools.calls.wait_for(1).remove(0);
        let player = "pacat --playback --format float32le --rate 44100 --channels 1";
        assert_eq!(call.command.join(" "), player);
        let recorded = cases.iter().find(|case| case.input == name).unwrap();
        let recorded = samples(&from_base64(&recorded.output["played"][0]["f32le_base64"]));
        let played = samples(&call.stdin.unwrap());
        assert_eq!(played.len(), recorded.len(), "{name}");
        let is_equal = |(played, recorded): (&f32, &f32)| (played - recorded).abs() < 1e-6;
        assert!(played.iter().zip(&recorded).all(is_equal), "{name}");
    }
}

#[test]
fn the_next_player_takes_over_when_one_fails() {
    let tools = ScriptedTools::new(&["pacat", "aplay"], |call| match call.program() {
        "pacat" => fails("no sound server"),
        _ => prints(""),
    });
    let bells = Arc::new(Recorder::default());
    let ring = {
        let bells = Arc::clone(&bells);
        move || bells.push(())
    };
    let cues = CueThread::with_commands(tools.clone(), ring).unwrap();
    // They are played one after another, so the first cue is done when the second one arrives.
    cues.play(Cue::Shutter);
    cues.play(Cue::Shutter);
    let calls = tools.calls.wait_for(3);
    assert_eq!(calls[1].command.join(" "), "aplay -q -t raw -f FLOAT_LE -r 44100 -c 1");
    assert_eq!(calls[1].stdin, calls[0].stdin);
    assert_eq!(bells.all(), []);
}

#[test]
fn the_bell_rings_when_no_player_works() {
    for players in [&["pacat", "aplay"][..], &[]] {
        let tools = ScriptedTools::new(players, |_| fails("no sound server"));
        let bells = Arc::new(Recorder::default());
        let ring = {
            let bells = Arc::clone(&bells);
            move || bells.push(())
        };
        let cues = CueThread::with_commands(tools.clone(), ring).unwrap();
        cues.play(Cue::VoiceError);
        bells.wait_for(1);
        assert_eq!(programs(&tools.calls.all()), players);
    }
}

#[test]
fn the_end_does_not_wait_for_a_player_that_hangs() {
    let (tools, release) = stuck_tools(&["pacat"]);
    let cues = CueThread::with_commands(tools.clone(), || {}).unwrap();
    cues.play(Cue::VoiceStop);
    tools.calls.wait_for(1);
    drop(cues);
    drop(release);
}
