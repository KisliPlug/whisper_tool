//! How an editor starts, saves and ends.

use std::env;
use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tool_core::screen::{EditorOutcome, EditorSession, PictureEditor, RgbImage, ScreenError};
use tool_editor::ExternalEditor;
use tool_fixtures::harness::Test;

use crate::fake_editor::{FIRST_FILE, Installation, PATIENCE, SESSIONS, Step, saved, wait_until};

pub(crate) const TESTS: &[Test] = &[
    ("the_picture_goes_to_the_editor_and_back", the_picture_goes_to_the_editor_and_back),
    ("an_editor_starts_before_there_is_a_picture", an_editor_starts_before_there_is_a_picture),
    ("an_editor_without_a_picture_ends", an_editor_without_a_picture_ends),
    ("an_editor_can_be_closed_before_it_has_a_picture", an_editor_can_be_closed_before_it_has_a_picture),
    ("an_editor_that_hangs_holds_nobody_up", an_editor_that_hangs_holds_nobody_up),
    ("nothing_stays_of_an_editor_that_cannot_start", nothing_stays_of_an_editor_that_cannot_start),
    ("a_crash_is_not_taken_for_a_cancelled_picture", a_crash_is_not_taken_for_a_cancelled_picture),
    ("all_open_editors_are_closed_together", all_open_editors_are_closed_together),
    ("a_save_that_has_begun_may_finish", a_save_that_has_begun_may_finish),
    ("a_save_that_takes_too_long_is_an_error", a_save_that_takes_too_long_is_an_error),
    ("an_editor_that_is_opened_later_stays_open", an_editor_that_is_opened_later_stays_open),
    ("an_editor_ends_when_nobody_waits_for_it", an_editor_ends_when_nobody_waits_for_it),
    ("abandoned_folders_are_removed_at_the_next_start", abandoned_folders_are_removed_at_the_next_start),
];

fn screenshot() -> RgbImage {
    RgbImage { width: 5, height: 2, pixels: (0..30).collect() }
}

fn open(editor: &ExternalEditor) -> Result<Box<dyn EditorSession>, ScreenError> {
    editor.prepare().open(Arc::new(screenshot()))
}

/// The editor starts to save, and goes on when the file `go` appears in the installation.
fn slow_save() -> [Step; 3] {
    [Step::BeginToSave, Step::WaitFor("go".to_owned()), Step::Save]
}

fn wait_for_first_file(installation: &Installation) {
    wait_until(|| installation.session_folders().iter().any(|folder| folder.join(FIRST_FILE).exists()));
}

fn the_picture_goes_to_the_editor_and_back() {
    // With an outcome nobody looks at the exit code.
    let installation = Installation::new(&[Step::Save, Step::Exit(1)]);
    let session = open(&installation.editor()).unwrap();
    assert_eq!(installation.session_folders().len(), 1);
    assert_eq!(session.wait(), Ok(saved(screenshot())));
    assert!(installation.session_folders().is_empty());
}

fn an_editor_starts_before_there_is_a_picture() {
    let installation = Installation::new(&[Step::ShowLife, Step::Save]);
    let editor = installation.editor().prepare();
    wait_until(|| installation.has_living_editor());
    assert_eq!(editor.open(Arc::new(screenshot())).unwrap().wait(), Ok(saved(screenshot())));
}

fn an_editor_without_a_picture_ends() {
    let installation = Installation::new(&[Step::ShowLife, Step::Save]);
    let editor = installation.editor().prepare();
    wait_until(|| installation.has_living_editor());
    drop(editor);
    assert!(!installation.has_living_editor());
    assert!(installation.session_folders().is_empty());
}

fn an_editor_can_be_closed_before_it_has_a_picture() {
    let installation = Installation::new(&[Step::stay_open()]);
    let editors = installation.editor();
    let editor = editors.prepare();
    editors.close_all();
    let session = editor.open(Arc::new(screenshot())).unwrap();
    assert_eq!(session.wait(), Ok(EditorOutcome::Discarded));
}

/// The picture is much larger than what the system keeps on its way from one program to another.
fn an_editor_that_hangs_holds_nobody_up() {
    let installation = Installation::new(&[Step::stay_open()]);
    let editors = installation.editor();
    let picture = RgbImage { width: 2000, height: 1000, pixels: vec![0; 6_000_000] };
    let session = editors.prepare().open(Arc::new(picture)).unwrap();
    editors.close_all();
    assert_eq!(session.wait(), Ok(EditorOutcome::Discarded));
}

fn nothing_stays_of_an_editor_that_cannot_start() {
    let installation = Installation::new(&[]);
    let text = installation.path("text");
    fs::write(&text, "not a program").unwrap();
    for program in [installation.path("missing"), text] {
        let editor = installation.editor_with(program.clone(), PATIENCE);
        let error = open(&editor).err().unwrap().to_string();
        assert!(error.starts_with(program.to_str().unwrap()), "{error}");
        assert!(installation.session_folders().is_empty());
    }
}

fn a_crash_is_not_taken_for_a_cancelled_picture() {
    let installation = Installation::new(&[Step::Exit(3)]);
    let error = open(&installation.editor()).unwrap().wait().unwrap_err().to_string();
    assert!(error.starts_with("the editor ended without a result") && error.contains('3'), "{error}");
    assert!(installation.session_folders().is_empty());
}

fn all_open_editors_are_closed_together() {
    let installation = Installation::new(&[Step::stay_open()]);
    let editor = installation.editor();
    let sessions = [open(&editor).unwrap(), open(&editor).unwrap()];
    assert_eq!(installation.session_folders().len(), 2);
    thread::scope(|scope| {
        let waiting = sessions.map(|session| scope.spawn(move || session.wait()));
        editor.close_all();
        for session in waiting {
            assert_eq!(session.join().unwrap(), Ok(EditorOutcome::Discarded));
        }
    });
    assert!(installation.session_folders().is_empty());
}

fn a_save_that_has_begun_may_finish() {
    let installation = Installation::new(&slow_save());
    let editor = installation.editor();
    let session = open(&editor).unwrap();
    wait_for_first_file(&installation);
    editor.close_all();
    fs::write(installation.path("go"), "").unwrap();
    assert_eq!(session.wait(), Ok(saved(screenshot())));
}

fn a_save_that_takes_too_long_is_an_error() {
    let installation = Installation::new(&slow_save());
    let editor = installation.editor_with(env::current_exe().unwrap(), Duration::ZERO);
    let session = open(&editor).unwrap();
    wait_for_first_file(&installation);
    editor.close_all();
    assert!(session.wait().is_err());
    assert!(installation.session_folders().is_empty());
}

fn an_editor_that_is_opened_later_stays_open() {
    let installation = Installation::new(&[Step::Save]);
    let editor = installation.editor();
    editor.close_all();
    assert_eq!(open(&editor).unwrap().wait(), Ok(saved(screenshot())));
}

fn an_editor_ends_when_nobody_waits_for_it() {
    let installation = Installation::new(&[Step::ShowLife, Step::stay_open()]);
    let session = open(&installation.editor()).unwrap();
    wait_until(|| installation.has_living_editor());
    drop(session);
    assert!(!installation.has_living_editor());
    assert!(installation.session_folders().is_empty());
}

/// A program that was killed could not remove its own.
fn abandoned_folders_are_removed_at_the_next_start() {
    let installation = Installation::new(&[]);
    let abandoned = installation.path(SESSIONS).join("whisper_annotator_abandoned");
    fs::create_dir(&abandoned).unwrap();
    fs::write(abandoned.join("session.lock"), "").unwrap();
    let _editor = installation.editor();
    wait_until(|| !abandoned.exists());
}
