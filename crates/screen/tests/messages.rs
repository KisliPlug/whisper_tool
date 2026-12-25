//! Replays recorded texts about saved screenshots, and checks the texts about recordings.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tool_core::notification::Notification;
use tool_core::screen::{Delivery, ScreenError};
use tool_fixtures::{Case, load};
use tool_screen::messages::{ExportedRecording, recording_empty, recording_exported};
use tool_screen::shot::{ClipboardFiles, SavedKind, SavedShot};
use tool_screen::video::export::ExportResult;

const DISK_FULL: &str = "[WinError 112] There is not enough space on the disk.";

fn cases(name: &str) -> Vec<Case> {
    load(env!("CARGO_MANIFEST_DIR"), name)
}

fn is_set(value: &Value) -> bool {
    value.as_bool().expect("yes or no")
}

fn clipboard_of(platform: &Value) -> ClipboardFiles {
    if platform == "windows" { ClipboardFiles::All } else { ClipboardFiles::FirstAsPicture }
}

fn numbered_pictures(count: &Value) -> Vec<PathBuf> {
    let count = count.as_u64().expect("a number");
    (0..count).map(|number| PathBuf::from(format!("p{number}.png"))).collect()
}

#[test]
fn the_popup_says_what_was_saved_and_copied() {
    for Case { index, input, output } in cases("saved_detail") {
        let kind = if is_set(&input["copied_images"]) {
            SavedKind::Pictures(Delivery::Files)
        } else if is_set(&input["png_only"]) {
            SavedKind::Pictures(Delivery::PathOfFirst)
        } else if is_set(&input["edit"]) {
            SavedKind::Project { folder: PathBuf::from("folder") }
        } else {
            SavedKind::Plain
        };
        let shot = SavedShot { kind, pictures: numbered_pictures(&input["count"]), clipboard_error: None };
        assert_eq!(shot.description(clipboard_of(&input["platform"])), output, "case {index}");
    }
}

#[test]
fn the_popup_names_the_folder_or_the_files() {
    for Case { index, input, output } in cases("saved_subject") {
        let is_project = is_set(&input["edit"]) && !is_set(&input["png_only"]);
        let kind = match input["out_dir"].as_str() {
            Some(folder) if is_project => SavedKind::Project { folder: PathBuf::from(folder) },
            _ => SavedKind::Pictures(Delivery::Files),
        };
        let paths = input["saved_paths"].as_array().unwrap();
        let pictures = paths.iter().map(|path| PathBuf::from(path.as_str().unwrap())).collect();
        let (label, subject) = SavedShot { kind, pictures, clipboard_error: None }.subject();
        assert_eq!(json!({ "label": label, "subject": subject }), output, "case {index}");
    }
}

#[test]
fn the_log_says_what_the_clipboard_has_got() {
    for Case { index, input, output } in cases("clipboard_notes") {
        let shot = SavedShot {
            kind: SavedKind::Pictures(Delivery::Files),
            pictures: numbered_pictures(&input["count"]),
            clipboard_error: input["error"].as_str().map(str::to_owned),
        };
        let note = shot.clipboard_note(clipboard_of(&input["platform"]));
        assert_eq!(note, output["clip_note"], "case {index}");
    }
}

/// The popup about a recording whose files have these errors, in the order GIF, MP4, frame grid.
fn popup(
    errors: [Option<&str>; 3],
    ended_early: Option<&str>,
    clipboard_error: Option<&str>,
) -> Notification {
    let names = [("recording.gif", "GIF"), ("recording.mp4", "MP4"), ("frames.png", "frame grid")];
    let file = |((file_name, label), error): ((&'static str, &'static str), Option<&str>)| ExportResult {
        file_name,
        label,
        error: error.map(ScreenError::new),
    };
    let files: Vec<_> = names.into_iter().zip(errors).map(file).collect();
    let ended_early = ended_early.map(ScreenError::new);
    recording_exported(&ExportedRecording {
        folder: Path::new("folder"),
        files: &files,
        ended_early: ended_early.as_ref(),
        clipboard_error,
    })
}

#[test]
fn a_complete_recording_is_a_success() {
    let message = "GIF, MP4 and frame grid saved. Folder path copied to clipboard.";
    let expected = Notification::success("Recording Saved", message).with_subject("Folder", "folder");
    assert_eq!(popup([None; 3], None, None), expected);
}

#[test]
fn a_path_that_was_not_copied_is_reported() {
    let message = "GIF, MP4 and frame grid saved, but folder path was not copied: busy";
    let expected =
        Notification::failure("Recording Saved, Clipboard Failed", message).with_subject("Folder", "folder");
    assert_eq!(popup([None; 3], None, Some("busy")), expected);
}

#[test]
fn missing_files_are_named_with_the_reason() {
    let one = popup([None, Some("ffmpeg was not found"), None], None, None);
    assert!(!one.succeeded);
    assert_eq!(one.title, "Recording Saved");
    assert_eq!(one.message, "GIF and frame grid saved, MP4 is missing. Folder path copied to clipboard.");
    assert_eq!(one.detail.as_deref(), Some("MP4: ffmpeg was not found"));

    let two = popup([Some("a"), None, Some("b")], None, Some("busy"));
    assert_eq!(two.title, "Recording Saved, Clipboard Failed");
    assert_eq!(two.message, "MP4 saved, GIF and frame grid are missing. Folder path was not copied: busy");
    assert_eq!(two.detail.as_deref(), Some("GIF: a\nframe grid: b"));
}

#[test]
fn a_recording_that_ended_early_is_no_success() {
    let popup = popup([None; 3], Some("the monitor is gone"), None);
    assert!(!popup.succeeded);
    assert_eq!(popup.title, "Recording Saved");
    assert_eq!(popup.message, "GIF, MP4 and frame grid saved. Folder path copied to clipboard.");
    assert_eq!(popup.detail.as_deref(), Some("The recording ended early: the monitor is gone"));
}

#[test]
fn a_recording_without_any_file_has_failed() {
    let full = popup([Some(DISK_FULL); 3], None, None);
    assert!(!full.succeeded);
    assert_eq!(full.title, "Recording Failed");
    assert_eq!(full.message, format!("Failed to export recording: {DISK_FULL}"));
    assert_eq!(full.subject_line().as_deref(), Some("Folder: folder"));
    assert_eq!(full.detail.as_deref(), Some("Folder path copied to clipboard."));

    let mixed = popup([Some("a"), Some("b"), Some("a")], None, Some("busy"));
    assert_eq!(mixed.message, "Failed to export recording: a; b");
    assert_eq!(mixed.detail.as_deref(), Some("Clipboard copy also failed: busy"));
}

#[test]
fn an_empty_recording_says_why() {
    let popup = recording_empty(None);
    assert_eq!(popup.message, "No frames were captured for this recording.");
    assert_eq!(popup.detail, None);
    let popup = recording_empty(Some(&ScreenError::new("the monitor is gone")));
    assert_eq!(popup.detail.as_deref(), Some("the monitor is gone"));
}
