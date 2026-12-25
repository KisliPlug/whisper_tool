//! Opens screenshots in the editor, where the user marks and describes things in them.
//!
//! Every editor is a process of its own, so that a crash of it leaves this program alone. It starts before there
//! is a screenshot, and gets that through its standard input. What the user has made of it comes back as files
//! in a folder that exists as long as the editor is open.

pub mod exchange;
mod external_editor;
mod picture_file;
mod process;
mod raw_picture;
mod session;
mod session_folder;
mod starting_editor;

pub use external_editor::ExternalEditor;
pub use session::EditorOptions;
