//! The sound of beeps.

use std::f64::consts::TAU;

use tool_core::cue::Tone;

pub(crate) const SAMPLE_RATE: u32 = 44_100;
/// The full range would be 1.0.
const VOLUME: f64 = 0.25;
/// 10 ms. A beep that starts or ends at full volume makes the loudspeaker click.
const LONGEST_FADE: usize = 441;

/// The beeps one after another without a pause: one channel, from -1.0 to 1.0.
pub(crate) fn synthesize(tones: &[Tone]) -> Vec<f32> {
    tones.iter().flat_map(|tone| beep(*tone)).collect()
}

fn beep(tone: Tone) -> Vec<f32> {
    let length = (u64::from(SAMPLE_RATE) * u64::from(tone.milliseconds) / 1000) as usize;
    let fade = (length / 10).clamp(2, LONGEST_FADE);
    let sample = |position: usize| {
        let distance_to_end = position.min(length - 1 - position);
        let gain = (distance_to_end as f64 / (fade - 1) as f64).min(1.0);
        let turns = f64::from(tone.hertz) * position as f64 / f64::from(SAMPLE_RATE);
        (VOLUME * gain * (TAU * turns).sin()) as f32
    };
    (0..length).map(sample).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn tone(hertz: u32, milliseconds: u32) -> Tone {
        Tone { hertz, milliseconds }
    }

    #[test]
    fn beeps_follow_each_other_without_a_pause() {
        let both = synthesize(&[tone(660, 80), tone(988, 100)]);
        assert_eq!(both.len(), 3528 + 4410);
        assert_eq!(both, [beep(tone(660, 80)), beep(tone(988, 100))].concat());
    }

    #[test]
    fn a_beep_starts_and_ends_in_silence() {
        for milliseconds in [1, 40, 150] {
            let beep = beep(tone(1000, milliseconds));
            let last = beep.len() - 1;
            assert_eq!((beep[0], beep[last]), (0.0, 0.0));
            assert!(beep[1].abs() < 0.02 && beep[last - 1].abs() < 0.03, "{milliseconds} ms");
            let loudest = beep.iter().fold(0.0, |loudest: f32, sample| loudest.max(sample.abs()));
            assert!((0.249..=0.25).contains(&loudest), "{milliseconds} ms: {loudest}");
        }
        assert!(beep(tone(1000, 0)).is_empty());
    }
}
