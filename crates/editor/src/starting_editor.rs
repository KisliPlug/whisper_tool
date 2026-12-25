//! An editor that starts while the user is still busy with something else.

use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use tool_core::screen::{EditorSession, PreparedEditor, RgbImage, ScreenError};
use tool_os::screen_error;

use crate::session::Session;

/// When this is dropped too early, the thread ends the editor as soon as it has started it.
pub(crate) struct StartingEditor {
    start: io::Result<JoinHandle<Result<Session, ScreenError>>>,
}

impl StartingEditor {
    /// Calls `start` in a thread of its own.
    pub(crate) fn new(start: impl FnOnce() -> Result<Session, ScreenError> + Send + 'static) -> Self {
        Self { start: thread::Builder::new().name("editor-start".to_owned()).spawn(start) }
    }
}

impl PreparedEditor for StartingEditor {
    fn open(self: Box<Self>, picture: Arc<RgbImage>) -> Result<Box<dyn EditorSession>, ScreenError> {
        let start = self.start.map_err(|error| screen_error(&error))?;
        // The caller saves the picture after an error, but not after a panic.
        let started =
            start.join().map_err(|_| ScreenError::new("internal error while the editor was started"));
        let mut session = started??;
        session.show(picture)?;
        Ok(Box::new(session))
    }
}
