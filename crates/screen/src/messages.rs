//! Texts of the popups.

use std::path::Path;

use tool_core::notification::Notification;
use tool_core::screen::ScreenError;

use crate::shot::{ClipboardFiles, SaveFailure, SavedShot, ShotMode, path_text, paths_text};
use crate::video::export::ExportResult;

pub fn shot_saved(shot: &SavedShot, clipboard: ClipboardFiles) -> Notification {
    let name = shot.name();
    let (label, subject) = shot.subject();
    let popup = match &shot.clipboard_error {
        None => Notification::success(format!("{name} Saved"), shot.description(clipboard)),
        Some(error) => Notification::failure(
            format!("{name} Saved, Clipboard Failed"),
            format!("Image saved, but clipboard copy failed: {error}"),
        ),
    };
    popup.with_subject(label, subject)
}

pub fn shot_not_saved(failure: &SaveFailure, output_folder: &Path) -> Notification {
    let popup = Notification::failure("Screenshot Failed", save_error(failure))
        .with_subject("File", path_text(output_folder));
    if failure.pictures.is_empty() {
        return popup;
    }
    popup.with_detail(format!("Saved before the error: {}", paths_text(&failure.pictures)))
}

/// The editor has failed, and the picture was saved without it. One popup tells both, because a second
/// one would replace the first at once.
pub fn editor_failed(problem: &str, rescued: &Result<SavedShot, SaveFailure>) -> Notification {
    let shot = match rescued {
        Ok(shot) => shot,
        Err(failure) => {
            return Notification::failure("Screenshot Failed", problem)
                .with_subject("Action", "annotated-screenshot")
                .with_detail(save_error(failure));
        }
    };
    let (label, subject) = shot.subject();
    let copied = match &shot.clipboard_error {
        None => "File path copied to clipboard.".to_owned(),
        Some(error) => format!("Clipboard copy failed: {error}"),
    };
    Notification::failure("Screenshot Saved, Annotator Failed", problem)
        .with_subject(label, subject)
        .with_detail(format!("The image was saved without annotations. {copied}"))
}

fn save_error(failure: &SaveFailure) -> String {
    format!("Could not save the screenshot: {}", failure.reason)
}

pub fn shot_failed(mode: ShotMode, reason: &str) -> Notification {
    Notification::failure("Screenshot Failed", reason).with_subject("Action", mode.name())
}

pub fn shot_refused() -> Notification {
    Notification::failure("Screenshot Failed", "Stop the active video recording before taking a screenshot.")
        .with_subject("Action", "screenshot")
}

pub fn recording_failed(reason: &str) -> Notification {
    Notification::failure("Recording Failed", reason).with_subject("Action", "screen-record")
}

pub fn recording_empty(ended_early: Option<&ScreenError>) -> Notification {
    let popup = recording_failed("No frames were captured for this recording.");
    match ended_early {
        None => popup,
        Some(reason) => popup.with_detail(reason.to_string()),
    }
}

/// Nothing of a recording could be saved.
pub fn recording_not_exported(reason: &str, folder: &Path) -> Notification {
    Notification::failure("Recording Failed", format!("Failed to export recording: {reason}"))
        .with_subject("Folder", path_text(folder))
}

/// What the export of a recording has led to.
pub struct ExportedRecording<'a> {
    pub folder: &'a Path,
    pub files: &'a [ExportResult],
    pub ended_early: Option<&'a ScreenError>,
    /// Why the clipboard does not have the path of the folder.
    pub clipboard_error: Option<&'a str>,
}

pub fn recording_exported(recording: &ExportedRecording<'_>) -> Notification {
    let failed: Vec<_> = failures(recording.files).collect();
    if failed.len() == recording.files.len() {
        let copied = match recording.clipboard_error {
            None => "Folder path copied to clipboard.".to_owned(),
            Some(error) => format!("Clipboard copy also failed: {error}"),
        };
        return recording_not_exported(&distinct_errors(&failed), recording.folder).with_detail(copied);
    }
    let title = match recording.clipboard_error {
        None => "Recording Saved",
        Some(_) => "Recording Saved, Clipboard Failed",
    };
    let problems = problems(recording, &failed);
    let popup = Notification {
        succeeded: problems.is_empty() && recording.clipboard_error.is_none(),
        ..Notification::success(title, saved_files(recording))
    }
    .with_subject("Folder", path_text(recording.folder));
    if problems.is_empty() { popup } else { popup.with_detail(problems) }
}

fn failures(files: &[ExportResult]) -> impl Iterator<Item = (&'static str, &ScreenError)> {
    files.iter().filter_map(|file| Some((file.label, file.error.as_ref()?)))
}

/// A full disk stops all files for the same reason. It is enough to say it once.
fn distinct_errors(failed: &[(&str, &ScreenError)]) -> String {
    let mut errors: Vec<String> = Vec::new();
    for (_, error) in failed {
        let error = error.to_string();
        if !errors.contains(&error) {
            errors.push(error);
        }
    }
    errors.join("; ")
}

fn saved_files(recording: &ExportedRecording<'_>) -> String {
    let labels = |failed: bool| {
        let files = recording.files.iter().filter(|file| file.error.is_some() == failed);
        files.map(|file| file.label).collect::<Vec<_>>()
    };
    let (saved, missing) = (listed(&labels(false)), labels(true));
    let files = match missing.len() {
        0 => format!("{saved} saved"),
        1 => format!("{saved} saved, {} is missing", missing[0]),
        _ => format!("{saved} saved, {} are missing", listed(&missing)),
    };
    match recording.clipboard_error {
        None => format!("{files}. Folder path copied to clipboard."),
        Some(error) if missing.is_empty() => format!("{files}, but folder path was not copied: {error}"),
        Some(error) => format!("{files}. Folder path was not copied: {error}"),
    }
}

/// One line for everything that went wrong with the recording itself.
fn problems(recording: &ExportedRecording<'_>, failed: &[(&str, &ScreenError)]) -> String {
    let ended_early = recording.ended_early.map(|reason| format!("The recording ended early: {reason}"));
    let missing = failed.iter().map(|(label, error)| format!("{label}: {error}"));
    ended_early.into_iter().chain(missing).collect::<Vec<_>>().join("\n")
}

/// `GIF, MP4 and frame grid`
fn listed(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [word] => (*word).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The program was told to end while a recording is being saved.
pub fn exit_waits_for_export() -> Notification {
    Notification::success(
        "Saving Recording",
        "The program ends when the recording is saved. Stop it once more to discard the recording.",
    )
}
