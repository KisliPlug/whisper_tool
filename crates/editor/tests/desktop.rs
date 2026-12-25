//! Checks that open the installed editor in front of a person. Run them one at a time:
//! `cargo test -p tool-editor --test desktop -- --ignored --test-threads 1 --nocapture`

use std::env::consts::EXE_SUFFIX;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::screen::{EditorOutcome, PictureEditor, RgbImage};
use tool_editor::ExternalEditor;

struct Console;

impl ActivityLog for Console {
    fn write(&self, _: Severity, line: &str) {
        println!("{line}");
    }
}

/// The editor in the folder `bin` of this working copy.
fn installed_editor() -> ExternalEditor {
    let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("bin");
    let log: Arc<dyn ActivityLog> = Arc::new(Console);
    ExternalEditor::new(programs.join(format!("whisper-annotator{EXE_SUFFIX}")), &log)
}

/// Red grows to the right and green to the bottom.
fn colorful_picture() -> RgbImage {
    let (width, height) = (640, 400);
    let color = |x: u32, y: u32| [(x * 255 / width) as u8, (y * 255 / height) as u8, 90];
    let pixels = (0..height).flat_map(|y| (0..width).flat_map(move |x| color(x, y))).collect();
    RgbImage { width, height, pixels }
}

/// The editor opens in front of all windows and has the keyboard. Save the picture in one of the three ways,
/// cancel, close the window, or end `whisper-annotator.exe` in the task manager.
#[test]
#[ignore = "needs a desktop"]
fn picture_is_edited_by_hand() {
    let picture = colorful_picture();
    match installed_editor().prepare().open(Arc::new(picture.clone())).unwrap().wait() {
        Ok(EditorOutcome::Discarded) => println!("cancelled"),
        Ok(EditorOutcome::Project { image, annotations }) => {
            assert!(image == picture, "a project contains the clean picture");
            println!("project: {}", String::from_utf8_lossy(&annotations));
        }
        Ok(EditorOutcome::Pictures { notes, delivery }) => {
            let names: Vec<_> = notes.iter().map(|note| &note.note_name).collect();
            println!("pictures of the notes {names:?} for the clipboard as {delivery:?}");
        }
        Err(error) => println!("failed: {error}"),
    }
}

/// Two editors open and disappear again after five seconds, without any input.
#[test]
#[ignore = "needs a desktop"]
fn open_editors_disappear_together() {
    let editor = installed_editor();
    let sessions = [(); 2].map(|()| editor.prepare().open(Arc::new(colorful_picture())).unwrap());
    thread::sleep(Duration::from_secs(5));
    editor.close_all();
    for session in sessions {
        assert_eq!(session.wait(), Ok(EditorOutcome::Discarded));
    }
}
