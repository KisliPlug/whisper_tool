//! Editors that are open side by side.

use std::mem;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use tool_core::activity_log::ActivityLog;
use tool_core::mutex::lock;
use tool_core::screen::{PictureEditor, PreparedEditor};
use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;

use crate::session::{EditorOptions, Session};
use crate::session_folder::remove_abandoned;
use crate::starting_editor::StartingEditor;

/// Opens pictures in the editor that is installed with this program.
pub struct ExternalEditor {
    program: PathBuf,
    options: EditorOptions,
    /// Closes the editors that are open now. Later ones get another switch.
    closing: Mutex<StopSwitch>,
}

impl ExternalEditor {
    pub fn new(program: PathBuf, log: &Arc<dyn ActivityLog>) -> Self {
        Self::with_options(program, EditorOptions::default(), log)
    }

    pub fn with_options(program: PathBuf, options: EditorOptions, log: &Arc<dyn ActivityLog>) -> Self {
        clean_up_in_background(options.session_root.clone(), log);
        Self { program, options, closing: Mutex::default() }
    }

    fn closing(&self) -> MutexGuard<'_, StopSwitch> {
        // The switch is replaced in one step, so a panic cannot leave it half changed.
        lock(&self.closing)
    }
}

/// The folder for temporary files can be large, and nobody waits for the result.
fn clean_up_in_background(session_root: PathBuf, log: &Arc<dyn ActivityLog>) {
    let thread_log = Arc::clone(log);
    let started = thread::Builder::new()
        .name("editor-clean-up".to_owned())
        .spawn(move || remove_abandoned(&session_root, thread_log.as_ref()));
    if let Err(error) = started {
        log.warning(&format!("SHOT_CLEANUP | not started: {}", error_text(&error)));
    }
}

impl PictureEditor for ExternalEditor {
    fn prepare(&self) -> Box<dyn PreparedEditor> {
        // Taken now, so that `close_all` also closes an editor that is still being started.
        let closing = self.closing().clone();
        let (program, options) = (self.program.clone(), self.options.clone());
        Box::new(StartingEditor::new(move || Session::start(&program, &options, closing)))
    }

    fn close_all(&self) {
        let closing = mem::take(&mut *self.closing());
        closing.stop();
    }
}
