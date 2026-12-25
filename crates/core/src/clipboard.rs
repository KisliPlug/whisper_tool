//! The port for everything that is copied to the clipboard.

use std::io;
use std::path::PathBuf;

pub trait Clipboard: Send + Sync {
    fn set_text(&self, text: &str) -> io::Result<()>;

    /// Windows copies the files themselves, so that they can be pasted in Explorer or a chat.
    /// Linux copies the first one as a picture.
    fn set_files(&self, files: &[PathBuf]) -> io::Result<()>;
}
