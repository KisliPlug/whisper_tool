//! One editor, from its start to its outcome.

use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tool_core::screen::{EditorOutcome, EditorSession, RgbImage, ScreenError};
use tool_core::stop_switch::StopSwitch;
use tool_os::{error_text, screen_error};

use crate::exchange::read_outcome;
use crate::process::EditorProcess;
use crate::session_folder::SessionFolder;

/// How often an open editor is checked. After a click on Save nobody notices this delay.
const CHECK_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Clone, Debug)]
pub struct EditorOptions {
    /// Every editor gets a folder of its own in this one.
    pub session_root: PathBuf,
    /// How long an editor may go on saving when all editors are closed.
    pub save_patience: Duration,
}

impl Default for EditorOptions {
    fn default() -> Self {
        // The program has two seconds for this when it ends, and the pictures still have to be stored.
        Self { session_root: env::temp_dir(), save_patience: Duration::from_millis(1500) }
    }
}

/// Dropping it ends the editor and removes its files.
pub(crate) struct Session {
    // Dropped before the folder, which cannot be removed while the editor uses it.
    process: EditorProcess,
    folder: SessionFolder,
    closing: StopSwitch,
    save_patience: Duration,
}

impl Session {
    /// The editor stays invisible until it gets a picture.
    pub(crate) fn start(
        program: &Path,
        options: &EditorOptions,
        closing: StopSwitch,
    ) -> Result<Self, ScreenError> {
        if !program.is_file() {
            return Err(ScreenError::new(format!("{} is missing", program.display())));
        }
        let folder = SessionFolder::create(&options.session_root).map_err(|error| screen_error(&error))?;
        let process = EditorProcess::start(program, folder.path())
            .map_err(|error| ScreenError::new(format!("{}: {}", program.display(), error_text(&error))))?;
        Ok(Self { process, folder, closing, save_patience: options.save_patience })
    }

    pub(crate) fn show(&mut self, picture: Arc<RgbImage>) -> Result<(), ScreenError> {
        self.process.show(picture).map_err(|error| screen_error(&error))
    }

    fn wait_for_end(&mut self) -> io::Result<ExitStatus> {
        let mut closing_since = None;
        loop {
            if let Some(status) = self.process.exit_status()? {
                return Ok(status);
            }
            if self.closing.is_stopped() {
                let since: Instant = *closing_since.get_or_insert_with(Instant::now);
                let is_saving = self.folder.has_results();
                if !is_saving || since.elapsed() >= self.save_patience {
                    self.process.end()?;
                }
            }
            thread::sleep(CHECK_INTERVAL);
        }
    }
}

impl EditorSession for Session {
    fn wait(mut self: Box<Self>) -> Result<EditorOutcome, ScreenError> {
        let status = self.wait_for_end().map_err(|error| screen_error(&error))?;
        if self.closing.is_stopped() && !self.folder.has_results() {
            return Ok(EditorOutcome::Discarded);
        }
        read_outcome(self.folder.path())
            .map_err(|error| screen_error(&error))?
            .ok_or_else(|| ScreenError::new(format!("the editor ended without a result ({status})")))
    }
}
