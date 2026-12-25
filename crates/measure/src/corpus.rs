//! Recordings, and what was said in them.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use tool_core::process_target::ProcessTarget;
use tool_os::error_text;

/// One recording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub id: String,
    pub audio: PathBuf,
    pub category: Category,
    /// What was said. Empty for silence and noise.
    pub reference: String,
    /// The program that a command ends. `None` when the words only sound like a command.
    pub expected_target: Option<String>,
    /// Words that have to be written as they are here.
    pub terms: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Ru,
    En,
    /// Both languages in one sentence.
    Mixed,
    Numbers,
    Terms,
    Command,
    Silence,
    Noise,
}

impl Category {
    pub fn is_speech(self) -> bool {
        !matches!(self, Self::Silence | Self::Noise)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Dictation,
    Command,
}

/// One line of the manifest. Other entries, for example the license of a recording, are left out.
#[derive(Deserialize)]
struct Row {
    id: String,
    audio: PathBuf,
    mode: Mode,
    category: Category,
    reference: String,
    /// `None` when it is missing, `Some(None)` when it is `null`.
    #[serde(default, deserialize_with = "present")]
    expected_target: Option<Option<String>>,
    #[serde(default)]
    terms: Vec<String>,
}

fn present<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(value).map(Some)
}

/// Reads a manifest: one JSON object in each line. The recordings lie next to it or below.
pub fn load(manifest: &Path) -> Result<Vec<Clip>, String> {
    let name = manifest.display();
    let text = fs::read_to_string(manifest).map_err(|error| format!("{name}: {}", error_text(&error)))?;
    let folder = manifest.parent().unwrap_or(Path::new(""));
    let mut ids = HashSet::new();
    let mut clips = Vec::new();
    for (number, line) in rows(&text) {
        let clip = clip(line, folder).map_err(|reason| format!("{name}, line {number}: {reason}"))?;
        if !ids.insert(clip.id.clone()) {
            return Err(format!("{name}, line {number}: there is another clip {}", clip.id));
        }
        clips.push(clip);
    }
    if clips.is_empty() { Err(format!("{name} is empty")) } else { Ok(clips) }
}

/// The lines that are not empty, with their numbers.
pub(crate) fn rows(manifest: &str) -> impl Iterator<Item = (usize, &str)> {
    let lines = manifest.trim_start_matches('\u{feff}').lines();
    lines.enumerate().map(|(index, line)| (index + 1, line)).filter(|(_, line)| !line.trim().is_empty())
}

fn clip(line: &str, folder: &Path) -> Result<Clip, String> {
    let row: Row = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let is_command = row.category == Category::Command;
    check(!row.id.trim().is_empty(), "the id is empty")?;
    check(is_command == (row.mode == Mode::Command), "mode and category do not fit together")?;
    check(row.category.is_speech() != row.reference.trim().is_empty(), "only speech has a reference")?;
    check(!is_command || row.expected_target.is_some(), "a command needs expected_target, or null for none")?;
    let expected_target = row.expected_target.flatten();
    if let Some(target) = &expected_target {
        check(is_command, "only a command has expected_target")?;
        check(ProcessTarget::new(target).is_some(), "expected_target is not part of a program name")?;
    }
    check(is_below(&row.audio), "the recording has to lie next to the manifest or below")?;
    let audio = folder.join(row.audio);
    check(audio.is_file(), "the recording does not exist")?;
    Ok(Clip {
        id: row.id,
        audio,
        category: row.category,
        reference: row.reference,
        expected_target,
        terms: row.terms,
    })
}

fn check(is_right: bool, otherwise: &str) -> Result<(), String> {
    if is_right { Ok(()) } else { Err(otherwise.to_owned()) }
}

/// A manifest from somebody else must not lead to other files.
fn is_below(path: &Path) -> bool {
    path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}
