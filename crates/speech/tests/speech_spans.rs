//! Replays the recorded cutting of silence.
#![expect(clippy::unwrap_used, reason = "a wrong fixture has to fail the test")]

use std::ops::Range;

use serde_json::Value;
use tool_fixtures::load;
use tool_speech::speech_spans::{SpanRules, WINDOW, amplified, collect_speech, speech_spans, window_count};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

fn number(value: &Value) -> usize {
    serde_json::from_value(value.clone()).unwrap()
}

fn ranges(value: &Value) -> Vec<Range<usize>> {
    let pairs: Vec<(usize, usize)> = serde_json::from_value(value.clone()).unwrap();
    pairs.into_iter().map(|(start, end)| start..end).collect()
}

/// Where the default rules find speech, in windows, not counting the padding.
fn phrases(probabilities: &[f32]) -> Vec<(usize, usize)> {
    let rules = SpanRules { padding: 0, ..SpanRules::default() };
    let spans = speech_spans(probabilities, probabilities.len() * WINDOW, &rules);
    spans.into_iter().map(|span| (span.start / WINDOW, span.end / WINDOW)).collect()
}

/// Ten windows of clear speech follow.
fn and_speech(beginning: &[f32]) -> Vec<f32> {
    [beginning, &[0.9; 10]].concat()
}

#[test]
fn a_phrase_begins_with_its_quiet_first_words() {
    assert_eq!(phrases(&and_speech(&[0.02, 0.06, 0.15, 0.28, 0.26, 0.25])), [(2, 16)]);
    // The noise before the first word does not belong to it.
    assert_eq!(phrases(&and_speech(&[0.4, 0.3, 0.1, 0.2])), [(3, 14)]);
}

#[test]
fn a_quiet_end_of_a_phrase_is_kept() {
    let silence = [0.05; 20];
    let mut recorded = vec![0.9, 0.4, 0.2, 0.3, 0.16];
    recorded.extend(silence);
    assert_eq!(phrases(&recorded), [(0, 5)]);
    // The next phrase looks back only as far as the silence in between.
    recorded.extend([0.2, 0.4]);
    assert_eq!(phrases(&and_speech(&recorded)), [(0, 5), (25, 37)]);
}

#[test]
fn quiet_words_between_short_pauses_are_kept() {
    let recorded = [&[0.9; 10][..], &[0.1], &[0.4; 60], &[0.1], &[0.9; 10]].concat();
    assert_eq!(phrases(&recorded), [(0, 82)]);
}

#[test]
fn the_beep_at_the_end_is_not_speech() {
    let nobody_speaks = [0.05; 40];
    // It comes with the release of the key. The recording goes on for 150 ms.
    let beep = [0.1, 0.6, 0.9, 0.8, 0.6];
    assert!(phrases(&[&nobody_speaks[..], &beep].concat()).is_empty());
    assert_eq!(phrases(&[&and_speech(&nobody_speaks)[..], &beep].concat()), [(40, 55)]);
}

#[test]
fn a_murmur_that_never_becomes_clear_is_not_speech() {
    assert!(phrases(&[0.1, 0.3, 0.49, 0.45, 0.2, 0.1]).is_empty());
}

#[test]
fn a_quiet_recording_is_amplified_within_limits() {
    assert_eq!(amplified(&[0.0, 0.0625, -0.125]), [0.0, 0.125, -0.25]);
    assert_eq!(amplified(&[0.0078125, -0.015625]), [0.078125, -0.15625]);
    assert_eq!(amplified(&[0.5, -0.9]), [0.5, -0.9]);
    assert_eq!(amplified(&[0.0, 0.0]), [0.0, 0.0]);
    assert!(amplified(&[]).is_empty());
}

/// In these cases a pause went on although the voice had come back quietly, and the quiet words were lost.
const LOST_WORDS: [usize; 6] = [19, 20, 56, 60, 64, 94];

/// Two ranges that touch each other are as good as one.
fn positions(ranges: Vec<Range<usize>>) -> Vec<usize> {
    ranges.into_iter().flatten().collect()
}

#[test]
fn speech_is_found_where_it_was_recorded() {
    // These cases are older than the default rules.
    let rules =
        SpanRules { starts_from: 0.5, silence_below: 0.35, shortest_last_phrase: 0, ..SpanRules::default() };
    for case in load(CRATE, "speech_timestamps") {
        let samples = number(&case.input["audio_len"]);
        let probabilities: Vec<f32> = serde_json::from_value(case.input["probabilities"].clone()).unwrap();
        assert_eq!(probabilities.len(), window_count(samples), "case {}", case.index);
        let found = positions(speech_spans(&probabilities, samples, &rules));
        let recorded = positions(ranges(&case.output));
        if LOST_WORDS.contains(&case.index) {
            assert!(found.len() > recorded.len(), "case {}", case.index);
            assert!(
                recorded.iter().all(|position| found.binary_search(position).is_ok()),
                "case {}",
                case.index
            );
        } else {
            assert!(found == recorded, "case {}", case.index);
        }
    }
}

#[test]
fn speech_is_joined_without_the_silence_in_between() {
    // Each sample has its own position as its value.
    let ramp = |positions: Range<usize>| positions.map(|position| position as f32);
    for case in load(CRATE, "speech_only") {
        let audio: Vec<f32> = ramp(0..number(&case.input["audio_len"])).collect();
        let speech = collect_speech(&audio, &ranges(&case.input["spans"]));
        let kept: Vec<f32> = ranges(&case.output["kept"]).into_iter().flat_map(ramp).collect();
        assert_eq!(speech, kept, "case {}", case.index);
        assert_eq!(speech.len(), number(&case.output["samples"]), "case {}", case.index);
    }
}
