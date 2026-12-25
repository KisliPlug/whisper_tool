//! Makes a corpus for benchmarks: recordings in one format, and spoken commands and terms, which no public
//! collection of recordings contains.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};
use tool_os::error_text;

use crate::corpus::{self, Clip};

/// What `sox` gets to do for the recognition: one channel, 16,000 samples in a second.
const FORMAT: [&str; 4] = ["rate", "16000", "channels", "1"];
/// Silence before and after a spoken text, in seconds.
const PAUSES: [&str; 3] = ["pad", "0.2", "0.3"];
const WORDS_PER_MINUTE: &str = "150";

/// Converts the recordings of the manifest `source` and lets `espeak-ng` speak the commands and terms of
/// the manifest `template`. The folder `target` must not exist yet.
pub fn prepare(source: &Path, template: &Path, target: &Path) -> Result<(), String> {
    let clips = corpus::load(source)?;
    let mut rows = rows(source)?;
    fs::create_dir(target).map_err(|error| failed(target, &error))?;
    for (clip, row) in clips.iter().zip(&rows) {
        convert(&clip.audio, &target.join(text(row, "audio")), &[])?;
    }
    let raw = target.join("spoken.wav");
    for row in self::rows(template)? {
        if ["command", "terms"].contains(&text(&row, "category")) {
            rows.push(speak(row, &raw, target)?);
        }
    }
    fs::remove_file(&raw).map_err(|error| failed(&raw, &error))?;
    let manifest = target.join("manifest.jsonl");
    let lines: String = rows.into_iter().map(|row| format!("{}\n", Value::Object(row))).collect();
    fs::write(&manifest, lines).map_err(|error| failed(&manifest, &error))?;
    corpus::load(&manifest).map(|_: Vec<Clip>| ())
}

/// The lines of a manifest with everything they contain.
fn rows(manifest: &Path) -> Result<Vec<Map<String, Value>>, String> {
    let content = fs::read_to_string(manifest).map_err(|error| failed(manifest, &error))?;
    let rows = corpus::rows(&content).map(|(_, line)| serde_json::from_str(line));
    rows.collect::<Result<_, _>>().map_err(|error| format!("{}: {error}", manifest.display()))
}

fn text<'a>(row: &'a Map<String, Value>, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Makes the recording for a row of the template and tells the row about it.
fn speak(mut row: Map<String, Value>, raw: &Path, target: &Path) -> Result<Map<String, Value>, String> {
    let id = format!("tts-{}", text(&row, "id"));
    let audio = format!("audio/{id}.wav");
    let reference = text(&row, "reference");
    let is_russian = reference.chars().any(|letter| ('\u{400}'..='\u{4ff}').contains(&letter));
    let voice = if is_russian { "ru" } else { "en-us" };
    let options = ["-v", voice, "-s", WORDS_PER_MINUTE, "-w"].map(OsStr::new);
    run("espeak-ng", options.into_iter().chain([raw.as_os_str(), OsStr::new(reference)]))?;
    convert(raw, &target.join(&audio), &PAUSES)?;
    row.insert("id".to_owned(), json!(id));
    row.insert("audio".to_owned(), json!(audio));
    row.insert("source".to_owned(), json!(format!("espeak-ng/{voice}")));
    Ok(row)
}

fn convert(from: &Path, to: &Path, effects: &[&str]) -> Result<(), String> {
    let folder = to.parent().unwrap_or(to);
    fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
    let files = [OsStr::new("-D"), from.as_os_str(), OsStr::new("-b"), OsStr::new("16"), to.as_os_str()];
    run("sox", files.into_iter().chain(FORMAT.iter().chain(effects).map(OsStr::new)))
}

fn run<'a>(program: &str, arguments: impl Iterator<Item = &'a OsStr>) -> Result<(), String> {
    let status = Command::new(program).args(arguments).stdin(Stdio::null()).status();
    let status = status.map_err(|error| format!("{program} cannot be started: {}", error_text(&error)))?;
    if status.success() { Ok(()) } else { Err(format!("{program} has failed ({status})")) }
}

fn failed(path: &Path, error: &io::Error) -> String {
    format!("{}: {}", path.display(), error_text(error))
}
