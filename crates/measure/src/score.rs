//! How well a text fits to what was said.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use tool_core::commands::parse_command;

use crate::corpus::{Category, Clip};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Score {
    Speech {
        reference_words: usize,
        /// Words that are wrong, missing or too many.
        word_errors: usize,
    },
    /// Only what a command would do counts, not its words. Nothing is carried out.
    Command {
        expected_target: Option<String>,
        target: Option<String>,
    },
    NoSpeech {
        has_text: bool,
    },
}

impl Score {
    pub fn of(text: &str, clip: &Clip) -> Self {
        match clip.category {
            Category::Command => Self::Command {
                expected_target: clip.expected_target.clone(),
                target: parse_command(text).map(|command| command.target.as_str().to_owned()),
            },
            Category::Silence | Category::Noise => Self::NoSpeech { has_text: !text.trim().is_empty() },
            _ => {
                let reference = words(&clip.reference);
                Self::Speech {
                    reference_words: reference.len(),
                    word_errors: distance(&reference, &words(text)),
                }
            }
        }
    }
}

/// The terms of the clip that the text does not contain as whole words, one after the other.
pub fn missing_terms(text: &str, clip: &Clip) -> Vec<String> {
    let text = words(text);
    let is_missing = |term: &&String| {
        let term = words(term);
        !text.windows(term.len().max(1)).any(|part| part == term)
    };
    clip.terms.iter().filter(is_missing).cloned().collect()
}

/// Upper and lower case and punctuation do not count, except inside of numbers: 3,5 is not 3,6.
fn words(text: &str) -> Vec<String> {
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)+|[\p{L}\p{N}]+").expect("the pattern is constant"));
    WORD.find_iter(&text.to_lowercase()).map(|word| word.as_str().to_owned()).collect()
}

/// How many words have to be replaced, added or removed to get from one text to the other.
fn distance(reference: &[String], text: &[String]) -> usize {
    let mut previous: Vec<usize> = (0..=text.len()).collect();
    for (row, expected) in reference.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, actual) in text.iter().enumerate() {
            let replaced = previous[column] + usize::from(expected != actual);
            let shorter = previous[column + 1].min(current[column]) + 1;
            current.push(replaced.min(shorter));
        }
        previous = current;
    }
    previous[text.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_the_punctuation_inside_of_numbers() {
        assert_eq!(words("Труба, 3,5 бара (DN_42)!"), ["труба", "3,5", "бара", "dn", "42"]);
        assert_eq!(words("…"), Vec::<String>::new());
    }

    #[test]
    fn every_difference_counts_once() {
        let errors = |reference, text| distance(&words(reference), &words(text));
        assert_eq!(errors("труба 42 мм", "труба 42 мм"), 0);
        assert_eq!(errors("труба 42 мм", "труба 24 мм"), 1);
        assert_eq!(errors("труба 42 мм", "42 мм стальная труба"), 3);
        assert_eq!(errors("труба 42 мм", ""), 3);
        assert_eq!(errors("", "thank you"), 2);
    }
}
