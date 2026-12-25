//! An installation whose editor is this test program.

use std::env;
use std::fs::{self, File, TryLockError};
use std::mem;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::screen::{Delivery, EditorOutcome, NotePicture, RgbImage};
use tool_editor::exchange::{receive_screenshot, write_outcome};
use tool_editor::{EditorOptions, ExternalEditor};

/// What the editor does, one after the other.
const STEPS: &str = "steps.json";
/// Where the folders of the sessions are created.
pub(crate) const SESSIONS: &str = "sessions";
/// The first file of [`Step::BeginToSave`].
pub(crate) const FIRST_FILE: &str = "first.png";
/// Locked by an editor that has performed [`Step::ShowLife`], until its end.
const SIGN_OF_LIFE: &str = "alive";

/// Longer than any step takes, even on a busy processor.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize)]
pub(crate) enum Step {
    /// See [`Installation::has_living_editor`].
    ShowLife,
    /// Waits for the screenshot and saves it as it is, see [`saved`].
    Save,
    BeginToSave,
    /// Waits for a file in the installation.
    WaitFor(String),
    Exit(i32),
}

impl Step {
    /// The user does nothing.
    pub(crate) fn stay_open() -> Self {
        Self::WaitFor("never".to_owned())
    }

    fn perform(&self, session_folder: &Path) {
        match self {
            Self::ShowLife => {
                let sign = File::create(installation_of(session_folder).join(SIGN_OF_LIFE)).unwrap();
                sign.lock().unwrap();
                // The system closes it at the end of this process.
                mem::forget(sign);
            }
            Self::Save => {
                write_outcome(session_folder, &saved(receive_screenshot().unwrap())).unwrap();
            }
            Self::BeginToSave => fs::write(session_folder.join(FIRST_FILE), "").unwrap(),
            Self::WaitFor(name) => wait_until(|| installation_of(session_folder).join(name).exists()),
            Self::Exit(code) => process::exit(*code),
        }
    }
}

/// What the user gets from [`Step::Save`].
pub(crate) fn saved(screenshot: RgbImage) -> EditorOutcome {
    let note = NotePicture { image: screenshot, note_name: Some("Door".to_owned()) };
    EditorOutcome::Pictures { notes: vec![note], delivery: Delivery::Files }
}

pub(crate) fn play(session_folder: &Path) {
    let steps = fs::read(installation_of(session_folder).join(STEPS)).unwrap();
    for step in serde_json::from_slice::<Vec<Step>>(&steps).unwrap() {
        step.perform(session_folder);
    }
}

fn installation_of(session_folder: &Path) -> &Path {
    session_folder.ancestors().nth(2).unwrap()
}

/// Removed when it is dropped, with the folders of its sessions.
pub(crate) struct Installation {
    folder: TempDir,
}

impl Installation {
    pub(crate) fn new(steps: &[Step]) -> Self {
        let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        fs::create_dir(folder.path().join(SESSIONS)).unwrap();
        fs::write(folder.path().join(STEPS), serde_json::to_vec(steps).unwrap()).unwrap();
        Self { folder }
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub(crate) fn editor(&self) -> ExternalEditor {
        self.editor_with(env::current_exe().unwrap(), PATIENCE)
    }

    pub(crate) fn editor_with(&self, program: PathBuf, save_patience: Duration) -> ExternalEditor {
        let options = EditorOptions { session_root: self.path(SESSIONS), save_patience };
        let log: Arc<dyn ActivityLog> = Arc::new(NoWarnings);
        ExternalEditor::with_options(program, options, &log)
    }

    /// Whether an editor runs that has performed [`Step::ShowLife`].
    pub(crate) fn has_living_editor(&self) -> bool {
        let sign = File::open(self.path(SIGN_OF_LIFE));
        sign.is_ok_and(|sign| matches!(sign.try_lock(), Err(TryLockError::WouldBlock)))
    }

    /// Folders of sessions that exist now.
    pub(crate) fn session_folders(&self) -> Vec<PathBuf> {
        fs::read_dir(self.path(SESSIONS)).unwrap().map(|entry| entry.unwrap().path()).collect()
    }
}

struct NoWarnings;

impl ActivityLog for NoWarnings {
    fn write(&self, _: Severity, line: &str) {
        panic!("{line}");
    }
}

pub(crate) fn wait_until(condition: impl Fn() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !condition() {
        assert!(Instant::now() < end, "nothing has happened");
        thread::sleep(Duration::from_millis(10));
    }
}
