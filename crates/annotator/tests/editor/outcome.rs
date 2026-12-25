//! What the application finds in the folder of the session after the window was closed.

use std::fs;
use std::path::Path;

use tempfile::TempDir;
use tool_annotator::outcome::leave_outcome;
use tool_core::screen::{EditorOutcome, RgbImage};
use tool_editor::exchange;

fn project() -> EditorOutcome {
    let image = RgbImage { width: 1, height: 1, pixels: vec![1, 2, 3] };
    EditorOutcome::Project { image, annotations: b"{}".to_vec() }
}

fn session_folder() -> TempDir {
    tempfile::tempdir().expect("there is room for a folder")
}

fn outcome_in(folder: &Path) -> Option<EditorOutcome> {
    exchange::read_outcome(folder).expect("the files can be read")
}

#[test]
fn closing_the_window_discards_the_picture() {
    let folder = session_folder();
    assert_eq!(leave_outcome(folder.path(), |_| Ok(())), Ok(()));
    assert_eq!(outcome_in(folder.path()), Some(EditorOutcome::Discarded));
}

#[test]
fn what_was_saved_is_the_outcome() {
    let folder = session_folder();
    assert_eq!(leave_outcome(folder.path(), |mut deliver| deliver(&project())), Ok(()));
    assert_eq!(outcome_in(folder.path()), Some(project()));
}

#[test]
fn a_user_can_give_up_when_nothing_can_be_saved() {
    let folder = session_folder();
    // Nothing can be written in the place of a folder.
    fs::create_dir(folder.path().join("annotations.json")).expect("the folder is empty");
    let show = |mut deliver: tool_annotator::window::Deliver<'_>| {
        assert!(deliver(&project()).is_err());
        Ok(())
    };
    assert_eq!(leave_outcome(folder.path(), show), Ok(()));
    assert_eq!(outcome_in(folder.path()), Some(EditorOutcome::Discarded));
}

#[test]
fn an_editor_that_fails_leaves_no_outcome() {
    let folder = session_folder();
    let failure = Err("there is no window".to_owned());
    assert_eq!(leave_outcome(folder.path(), |_| failure.clone()), failure);
    assert_eq!(outcome_in(folder.path()), None);
}
