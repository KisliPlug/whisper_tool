//! Arithmetic with sound samples.

/// How loud a piece of sound is. 1.0 is the loudest possible sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Loudness {
    /// Root mean square, the average over the whole piece.
    pub(crate) rms: f64,
    pub(crate) peak: f64,
}

impl Loudness {
    /// Leaves out samples that are not numbers. A driver that delivers one must not hide the rest.
    pub(crate) fn of(samples: &[f32]) -> Self {
        let (mut count, mut sum, mut peak) = (0_usize, 0.0, 0.0_f64);
        for sample in samples.iter().copied().filter(|sample| sample.is_finite()).map(f64::from) {
            count += 1;
            sum += sample * sample;
            peak = peak.max(sample.abs());
        }
        Self { rms: (sum / count.max(1) as f64).sqrt(), peak }
    }
}

/// Changes the sample rate by drawing straight lines between neighbors.
///
/// There is no low-pass filter on purpose: all recognition results so far belong to this sound.
pub fn resample(samples: Vec<f32>, from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || samples.len() < 2 {
        return samples;
    }
    let exact_length = samples.len() as f64 * f64::from(to_rate) / f64::from(from_rate);
    let length = (exact_length.round_ties_even() as usize).max(1);
    let last = samples.len() - 1;
    // The first and the last sample stay where they are.
    let step = last as f64 / (length.max(2) - 1) as f64;
    let sample_at = |index: usize| {
        let position = index as f64 * step;
        let left = (position as usize).min(last - 1);
        let (start, end) = (f64::from(samples[left]), f64::from(samples[left + 1]));
        ((end - start) * (position - left as f64) + start) as f32
    };
    (0..length).map(sample_at).collect()
}

#[cfg(test)]
mod tests {
    use std::iter;

    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use tool_fixtures::Case;

    use super::*;
    use crate::fixtures::{number, replay, samples};

    #[test]
    fn loudness_replays_recorded_cases() {
        const CHANGED: &[(usize, &str)] = &[(12, "the squares of huge samples do not overflow any more")];
        replay("audio_levels", CHANGED, |Case { index, input, output }| {
            let loudness = Loudness::of(&samples(&input));
            assert!((loudness.rms - number(&output[0])).abs() < 1e-6, "case {index}: {loudness:?}");
            assert_eq!(loudness.peak, number(&output[1]), "case {index}");
        });
    }

    #[test]
    fn huge_samples_have_a_finite_loudness() {
        let loudness = Loudness::of(&[1e20, -1e20]);
        assert_eq!(loudness, Loudness { rms: f64::from(1e20_f32), peak: f64::from(1e20_f32) });
    }

    #[test]
    fn samples_that_are_not_numbers_do_not_hide_the_rest() {
        let broken = [f32::NAN, 0.5, f32::INFINITY, -0.25, f32::NEG_INFINITY];
        assert_eq!(Loudness::of(&broken), Loudness::of(&[0.5, -0.25]));
        assert_eq!(Loudness::of(&broken).peak, 0.5);
        assert_eq!(Loudness::of(&[f32::NAN; 3]), Loudness { rms: 0.0, peak: 0.0 });
    }

    #[test]
    fn resampling_replays_recorded_cases_bit_by_bit() {
        replay("convert_to_output_rate", &[], |Case { index, input, output }| {
            let (from_rate, to_rate) = rates(&input);
            let resampled = resample(samples(&input["samples"]), from_rate, to_rate);
            let expected = samples(&output);
            assert_eq!(resampled.len(), expected.len(), "case {index}");
            for (position, (actual, expected)) in resampled.iter().zip(&expected).enumerate() {
                let is_equal = actual == expected || (actual.is_nan() && expected.is_nan());
                assert!(is_equal, "case {index}, sample {position}: {actual} instead of {expected}");
            }
        });
    }

    #[test]
    fn resampling_replays_recorded_phrases_of_half_a_minute() {
        replay("convert_to_output_rate_long", &[], |Case { index, input, output }| {
            let count = input["count"].as_u64().unwrap() as usize;
            let phrase = noise(input["noise_seed"].as_u64().unwrap()).take(count).collect();
            let (from_rate, to_rate) = rates(&input);
            let resampled = resample(phrase, from_rate, to_rate);
            assert_eq!(resampled.len() as u64, output["count"].as_u64().unwrap(), "case {index}");

            let bytes: Vec<u8> = resampled.into_iter().flat_map(f32::to_le_bytes).collect();
            let digest: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(digest, output["sha256_f32le"], "case {index}");
        });
    }

    fn rates(input: &Value) -> (u32, u32) {
        let rate = |key: &str| input[key].as_u64().unwrap() as u32;
        (rate("source_rate"), rate("output_rate"))
    }

    /// The generator that the recorded phrases were made with.
    fn noise(seed: u64) -> impl Iterator<Item = f32> {
        let next = |state: &u64| Some((state * 1_103_515_245 + 12_345) % (1 << 31));
        let states = iter::successors(Some(seed), next).skip(1);
        states.map(|state| (((state >> 8) & 0xffff) as f32 - 32_768.0) / 32_768.0)
    }
}
