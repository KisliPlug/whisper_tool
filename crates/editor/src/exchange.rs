//! What this program and an editor give to each other. Both use this module, so they always agree about it.
//!
//! The editor gets the screenshot through its standard input, as soon as there is one. The outcome consists of
//! files in the folder of the session.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ChildStdin;

use serde::{Deserialize, Serialize};
use tool_core::screen::{Delivery, EditorOutcome, NotePicture, RgbImage};

use crate::picture_file::{read_picture, write_picture};
use crate::raw_picture;

/// Written last: when it is there, the other files are complete.
const RESULT: &str = "result.json";
const ANNOTATIONS: &str = "annotations.json";

/// What the user has done. The pictures are files of their own.
#[derive(Deserialize, Serialize)]
enum ResultFile {
    Discarded,
    Project,
    /// One picture for each name.
    Pictures {
        note_names: Vec<Option<String>>,
        as_files: bool,
    },
}

/// Takes as long as the editor needs to read it.
pub(crate) fn send_screenshot(screenshot: &RgbImage, editor_input: ChildStdin) -> io::Result<()> {
    raw_picture::write(screenshot, editor_input)
}

/// For the editor. Waits until the application has sent the screenshot. An error can mean that there is none.
pub fn receive_screenshot() -> io::Result<RgbImage> {
    raw_picture::read(io::stdin().lock())
}

/// For the editor. Can be repeated after an error. Until it succeeds, the application finds no outcome.
pub fn write_outcome(session_folder: &Path, outcome: &EditorOutcome) -> io::Result<()> {
    let result = write_files(session_folder, outcome)?;
    // The application may look into the folder at any moment.
    let provisional = session_folder.join("result.new");
    fs::write(&provisional, serde_json::to_vec(&result)?)?;
    fs::rename(provisional, session_folder.join(RESULT))
}

fn write_files(session_folder: &Path, outcome: &EditorOutcome) -> io::Result<ResultFile> {
    match outcome {
        EditorOutcome::Discarded => Ok(ResultFile::Discarded),
        EditorOutcome::Project { image, annotations } => {
            write_picture(&edited_picture(session_folder, 0), image)?;
            fs::write(session_folder.join(ANNOTATIONS), annotations)?;
            Ok(ResultFile::Project)
        }
        EditorOutcome::Pictures { notes, delivery } => {
            for (index, note) in notes.iter().enumerate() {
                write_picture(&edited_picture(session_folder, index), &note.image)?;
            }
            let note_names = notes.iter().map(|note| note.note_name.clone()).collect();
            Ok(ResultFile::Pictures { note_names, as_files: *delivery == Delivery::Files })
        }
    }
}

/// `None` when the editor has not written an outcome.
pub fn read_outcome(session_folder: &Path) -> io::Result<Option<EditorOutcome>> {
    let result = match fs::read(session_folder.join(RESULT)) {
        Ok(text) => serde_json::from_slice(&text)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    read_files(session_folder, result).map(Some)
}

fn read_files(session_folder: &Path, result: ResultFile) -> io::Result<EditorOutcome> {
    match result {
        ResultFile::Discarded => Ok(EditorOutcome::Discarded),
        ResultFile::Project => Ok(EditorOutcome::Project {
            image: read_picture(&edited_picture(session_folder, 0))?,
            annotations: fs::read(session_folder.join(ANNOTATIONS))?,
        }),
        ResultFile::Pictures { note_names, as_files } => {
            let picture = |(index, note_name)| {
                let image = read_picture(&edited_picture(session_folder, index))?;
                Ok(NotePicture { image, note_name })
            };
            let notes = note_names.into_iter().enumerate().map(picture).collect::<io::Result<_>>()?;
            let delivery = if as_files { Delivery::Files } else { Delivery::PathOfFirst };
            Ok(EditorOutcome::Pictures { notes, delivery })
        }
    }
}

fn edited_picture(session_folder: &Path, index: usize) -> PathBuf {
    session_folder.join(format!("edited_{index}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(level: u8) -> RgbImage {
        RgbImage { width: 2, height: 1, pixels: vec![level; 6] }
    }

    fn note(level: u8, name: Option<&str>) -> NotePicture {
        NotePicture { image: picture(level), note_name: name.map(str::to_owned) }
    }

    #[test]
    fn every_outcome_arrives_at_the_application() {
        let notes = || vec![note(1, Some("Door")), note(2, None)];
        let outcomes = [
            EditorOutcome::Discarded,
            EditorOutcome::Project { image: picture(7), annotations: b"{\"notes\": []}".to_vec() },
            EditorOutcome::Pictures { notes: notes(), delivery: Delivery::Files },
            EditorOutcome::Pictures { notes: notes(), delivery: Delivery::PathOfFirst },
        ];
        for outcome in outcomes {
            let folder = tempfile::tempdir().unwrap();
            assert_eq!(read_outcome(folder.path()).unwrap(), None);
            write_outcome(folder.path(), &outcome).unwrap();
            assert_eq!(read_outcome(folder.path()).unwrap(), Some(outcome));
        }
    }

    #[test]
    fn a_second_attempt_replaces_the_files_of_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let project = |level| EditorOutcome::Project { image: picture(level), annotations: b"{}".to_vec() };
        // A folder in the place of the annotations is an error of the disk that the user can repair.
        fs::create_dir(folder.path().join(ANNOTATIONS)).unwrap();
        assert!(write_outcome(folder.path(), &project(1)).is_err());
        assert_eq!(read_outcome(folder.path()).unwrap(), None);

        fs::remove_dir(folder.path().join(ANNOTATIONS)).unwrap();
        write_outcome(folder.path(), &project(2)).unwrap();
        assert_eq!(read_outcome(folder.path()).unwrap(), Some(project(2)));
    }

    #[test]
    fn a_picture_that_is_missing_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let notes = vec![note(1, None), note(2, None)];
        write_outcome(folder.path(), &EditorOutcome::Pictures { notes, delivery: Delivery::Files }).unwrap();
        fs::remove_file(edited_picture(folder.path(), 1)).unwrap();
        assert!(read_outcome(folder.path()).is_err());
    }
}
