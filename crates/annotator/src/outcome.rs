//! What the application finds when the editor has ended.

use std::path::Path;

use tool_core::screen::EditorOutcome;
use tool_editor::exchange::write_outcome;
use tool_os::error_text;

use crate::window::Deliver;

/// Leaves an outcome in the folder, also when the user closes the window without saving. The application takes
/// a missing outcome for a crash. `show` returns when the window is closed.
pub fn leave_outcome(
    folder: &Path,
    show: impl FnOnce(Deliver<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let write = |outcome: &EditorOutcome| write_outcome(folder, outcome).map_err(|error| error_text(&error));
    let mut is_saved = false;
    let deliver = |outcome: &EditorOutcome| {
        write(outcome)?;
        is_saved = true;
        Ok(())
    };
    show(Box::new(deliver))?;
    if is_saved { Ok(()) } else { write(&EditorOutcome::Discarded) }
}
