//! The model always hears 30 s at once. What it gets of shorter and of longer recordings.

use tool_core::speech::SAMPLE_RATE;

const WINDOW: usize = 30 * SAMPLE_RATE as usize;

/// whisper.cpp looks at the sound once in this many samples.
const STEP: usize = SAMPLE_RATE as usize / 100;

/// A single sample of this size in each step sounds the same at all times and frequencies, and so loud that the
/// model sees a zero.
const PULSE: f32 = 0.063;

/// As much of the speech as the model hears at once. The language is told from it.
pub(super) fn first_window(speech: &[f32]) -> &[f32] {
    speech.get(..WINDOW).unwrap_or(speech)
}

/// The speech and behind it an even, very quiet sound, until the model has enough to hear.
///
/// whisper.cpp would add complete silence. Short phrases then look like quotations to the model: it puts them in
/// quotation marks, and it gets more words wrong.
pub(super) fn with_quiet_tail(speech: &[f32]) -> Vec<f32> {
    // The first window begins with the speech, a later one anywhere in it.
    let length = if speech.len() <= WINDOW { WINDOW } else { speech.len() + WINDOW };
    let mut sound = speech.to_vec();
    sound.resize(length, 0.0);
    let first_step = speech.len().next_multiple_of(STEP);
    for sample in sound.iter_mut().skip(first_step).step_by(STEP) {
        *sample = PULSE;
    }
    sound
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn the_first_window_ends_after_thirty_seconds() {
        let speech = vec![0.5; WINDOW + 1];
        assert_eq!(first_window(&speech).len(), WINDOW);
        assert_eq!(first_window(&speech[..STEP]).len(), STEP);
    }

    #[test]
    fn a_short_phrase_fills_one_window() {
        let speech = [0.5; 3 * STEP + 1];
        let sound = with_quiet_tail(&speech);
        assert_eq!(sound.len(), WINDOW);
        assert_eq!(sound[..speech.len()], speech);
        for (position, sample) in sound.iter().enumerate().skip(speech.len()) {
            let expected = if position.is_multiple_of(STEP) { PULSE } else { 0.0 };
            assert_eq!(*sample, expected, "{position}");
        }
    }

    #[test]
    fn a_long_recording_is_followed_by_a_whole_window() {
        assert_eq!(with_quiet_tail(&vec![0.5; WINDOW]).len(), WINDOW);
        assert_eq!(with_quiet_tail(&vec![0.5; WINDOW + 1]).len(), 2 * WINDOW + 1);
    }

    /// Calculates like whisper.cpp what the model sees of a piece of 400 samples.
    #[test]
    fn the_model_sees_the_tail_as_zero() {
        let sound = with_quiet_tail(&[0.5]);
        let middle = 10 * STEP;
        for frequency in 1..200_u16 {
            let (mut cosine, mut sine) = (0.0, 0.0);
            for (position, sample) in (0..400_u16).zip(&sound[middle - 200..middle + 200]) {
                let turn = TAU * f32::from(position) / 400.0;
                let weighted = sample * (0.5 - 0.5 * turn.cos());
                cosine += weighted * (turn * f32::from(frequency)).cos();
                sine += weighted * (turn * f32::from(frequency)).sin();
            }
            // The filter of every band adds up to 1/40.
            let energy = (cosine * cosine + sine * sine) / 40.0;
            let seen = (energy.log10() + 4.0) / 4.0;
            assert!(seen.abs() < 0.05, "{frequency}: {seen}");
        }
    }
}
