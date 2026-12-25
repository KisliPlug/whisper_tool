//! Which parts of a recording contain speech.

use std::ops::Range;

/// Samples that the speech model scores at once.
pub const WINDOW: usize = 512;

/// All lengths are in samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanRules {
    /// A phrase has at least one window with this probability.
    pub speech_from: f32,
    /// The windows before that one belong to the phrase as long as they reach this value.
    pub starts_from: f32,
    /// Silence lasts as long as the probability is below this value.
    pub silence_below: f32,
    /// Shorter silence does not end a phrase.
    pub shortest_silence: usize,
    /// What begins later before the end of the recording is no phrase, but the beep after the release of the key.
    pub shortest_last_phrase: usize,
    /// Kept before and after each phrase.
    pub padding: usize,
}

impl Default for SpanRules {
    /// A quiet voice needs up to a second to reach 0.5, but it leaves the silence at once. With 0.15 at both ends
    /// the first words survive, and noise is still not taken for speech.
    fn default() -> Self {
        Self {
            speech_from: 0.5,
            starts_from: 0.15,
            silence_below: 0.15,
            shortest_silence: 8_000,
            shortest_last_phrase: 4_000,
            padding: 6_400,
        }
    }
}

/// A copy for the model that finds speech. It hardly notices a quiet voice, which the speech model understands
/// without trouble. With more amplification it would take the noise of a room for speech.
pub fn amplified(recording: &[f32]) -> Vec<f32> {
    const PEAK: f32 = 0.25;
    const LIMIT: f32 = 10.0;
    let peak = recording.iter().fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let factor = (PEAK / peak).clamp(1.0, LIMIT);
    recording.iter().map(|sample| sample * factor).collect()
}

/// How many windows the model has to score. Audio is always padded with zeros, even when it fills the
/// last window exactly.
pub fn window_count(audio_length: usize) -> usize {
    audio_length / WINDOW + 1
}

/// Pauses up to twice the padding survive, longer ones shrink to that length.
pub fn speech_spans(probabilities: &[f32], audio_length: usize, rules: &SpanRules) -> Vec<Range<usize>> {
    let mut spans = unpadded_spans(probabilities, audio_length, rules);
    pad(&mut spans, audio_length, rules.padding);
    spans
}

fn unpadded_spans(probabilities: &[f32], audio_length: usize, rules: &SpanRules) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut possible_start: Option<usize> = None;
    let mut speech_start: Option<usize> = None;
    let mut silence_start: Option<usize> = None;
    for (index, &probability) in probabilities.iter().enumerate() {
        let position = index * WINDOW;
        possible_start = (probability >= rules.starts_from).then(|| possible_start.unwrap_or(position));
        if probability >= rules.speech_from {
            speech_start = speech_start.or(possible_start);
        }
        if probability >= rules.silence_below {
            silence_start = None;
            continue;
        }
        let Some(start) = speech_start else { continue };
        let silence = *silence_start.get_or_insert(position);
        if position - silence >= rules.shortest_silence {
            spans.push(start..silence);
            speech_start = None;
            silence_start = None;
        }
    }
    if let Some(start) = speech_start.filter(|&start| start + rules.shortest_last_phrase < audio_length) {
        spans.push(start..audio_length);
    }
    spans
}

fn pad(spans: &mut [Range<usize>], audio_length: usize, padding: usize) {
    for index in 1..spans.len() {
        let gap = spans[index].start - spans[index - 1].end;
        let share = if gap < 2 * padding { gap / 2 } else { padding };
        spans[index - 1].end += share;
        spans[index].start -= share;
    }
    if let Some(first) = spans.first_mut() {
        first.start = first.start.saturating_sub(padding);
    }
    if let Some(last) = spans.last_mut() {
        last.end = (last.end + padding).min(audio_length);
    }
}

pub fn collect_speech(audio: &[f32], spans: &[Range<usize>]) -> Vec<f32> {
    let length = spans.iter().map(ExactSizeIterator::len).sum();
    let mut speech = Vec::with_capacity(length);
    for span in spans {
        speech.extend_from_slice(&audio[span.clone()]);
    }
    speech
}
