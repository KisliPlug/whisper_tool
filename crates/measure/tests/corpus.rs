//! Which manifests are accepted.

#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::{env, fs};

use tempfile::TempDir;
use tool_measure::corpus::{Category, Clip, load};

/// A folder with one empty recording and a manifest.
fn corpus(manifest: &str) -> (TempDir, Result<Vec<Clip>, String>) {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("audio")).unwrap();
    fs::write(folder.path().join("audio/1.wav"), "").unwrap();
    let path = folder.path().join("manifest.jsonl");
    fs::write(&path, manifest).unwrap();
    let clips = load(&path);
    (folder, clips)
}

fn error(manifest: &str) -> String {
    corpus(manifest).1.unwrap_err()
}

#[test]
fn recordings_lie_next_to_the_manifest() {
    let (folder, clips) = corpus(concat!(
        "\u{feff}",
        r#"{"id":"1","audio":"audio/1.wav","mode":"dictation","category":"mixed","reference":"Открой Revit","license":"CC"}"#,
        "\n\n",
        r#"{"id":"2","audio":"audio/1.wav","mode":"command","category":"command","reference":"Open it","expected_target":null}"#,
    ));
    let audio = folder.path().join("audio/1.wav");
    let first = Clip {
        id: "1".to_owned(),
        audio: audio.clone(),
        category: Category::Mixed,
        reference: "Открой Revit".to_owned(),
        expected_target: None,
        terms: vec![],
    };
    let second = Clip {
        id: "2".to_owned(),
        category: Category::Command,
        reference: "Open it".to_owned(),
        ..first.clone()
    };
    assert_eq!(clips, Ok(vec![first, second]));
}

#[test]
fn other_files_cannot_be_named() {
    let outside = env::current_exe().unwrap();
    for audio in ["../manifest.jsonl", "audio/../../secret.wav", outside.to_str().unwrap()] {
        let row = serde_json::json!({
            "id": "1", "audio": audio, "mode": "dictation", "category": "ru", "reference": "Текст",
        });
        assert!(error(&row.to_string()).ends_with("next to the manifest or below"), "{audio}");
    }
}

#[test]
fn a_mistake_is_told_with_its_line() {
    let row = |rest: &str| format!(r#"{{"id":"1","audio":"audio/1.wav",{rest}}}"#);
    let good = row(r#""mode":"dictation","category":"ru","reference":"Текст""#);
    for (bad, reason) in [
        (row(r#""mode":"command","category":"ru","reference":"Текст""#), "mode and category"),
        (row(r#""mode":"dictation","category":"ru","reference":" ""#), "only speech has a reference"),
        (row(r#""mode":"dictation","category":"noise","reference":"Текст""#), "only speech has a reference"),
        (
            row(r#""mode":"command","category":"command","reference":"Text""#),
            "a command needs expected_target",
        ),
        (
            row(r#""mode":"command","category":"command","reference":"Text","expected_target":"Re vit""#),
            "not part of a program name",
        ),
        (good.replace("1.wav", "2.wav"), "does not exist"),
        (good.clone(), "there is another clip 1"),
    ] {
        let error = error(&format!("{good}\n{bad}"));
        assert!(error.contains("line 2: ") && error.contains(reason), "{bad}: {error}");
    }
    assert!(error("\n").ends_with("is empty"));
}
