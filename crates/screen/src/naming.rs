//! File names that come from the names of notes.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

const MAX_SLUG_CHARACTERS: usize = 40;

/// Turns the name of a note into a part of a file name. Letters and digits of all languages stay.
///
/// The result is empty when nothing of the name can be used. The cut comes last, so a long name can end
/// with an underscore.
pub fn slug(name: &str) -> String {
    static NOT_A_WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}_\-]+").expect("the pattern is constant"));
    let joined = NOT_A_WORD.replace_all(name, "_");
    joined.trim_matches('_').chars().take(MAX_SLUG_CHARACTERS).collect()
}

/// Beginnings of the file names of pictures that are saved together, in the same order.
///
/// They share one time stamp, so equal names get a number here. A single picture needs no name.
pub fn batch_stems(note_names: &[Option<&str>]) -> Vec<String> {
    const STEM: &str = "screenshot";
    if note_names.len() == 1 {
        return vec![STEM.to_owned()];
    }
    let mut used = HashSet::new();
    let stem = |(index, name): (usize, &Option<&str>)| {
        let slug = name.map(slug).filter(|slug| !slug.is_empty());
        let slug = slug.unwrap_or_else(|| format!("note_{}", index + 1));
        let stem = unused_name(&format!("{STEM}_{slug}"), &used);
        used.insert(stem.clone());
        stem
    };
    note_names.iter().enumerate().map(stem).collect()
}

fn unused_name(name: &str, used: &HashSet<String>) -> String {
    let mut candidate = name.to_owned();
    let mut number = 1;
    while used.contains(&candidate) {
        number += 1;
        candidate = format!("{name}_{number}");
    }
    candidate
}
