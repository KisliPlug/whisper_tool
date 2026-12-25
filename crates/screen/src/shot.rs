//! Screenshots that have been saved, and how popups and the log describe them.

use std::path::{Path, PathBuf};

use tool_core::screen::Delivery;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotMode {
    /// Saved as it is.
    Plain,
    /// Opened in the editor first.
    Edit,
}

impl ShotMode {
    /// The name in log lines and popups.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Edit => "edit",
        }
    }
}

/// What the clipboard of this system takes when finished pictures are copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardFiles {
    /// All files, to be pasted into a folder or a chat.
    All,
    /// The first one, as a picture.
    FirstAsPicture,
}

impl ClipboardFiles {
    pub const fn of_this_system() -> Self {
        if cfg!(windows) { Self::All } else { Self::FirstAsPicture }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedKind {
    /// The picture as it was taken.
    Plain,
    /// The clean picture and its annotations, in a folder of their own.
    Project { folder: PathBuf },
    /// Finished pictures from the editor.
    Pictures(Delivery),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedShot {
    pub kind: SavedKind,
    pub pictures: Vec<PathBuf>,
    /// Why the clipboard does not have it.
    pub clipboard_error: Option<String>,
}

impl SavedShot {
    /// The name in titles of popups.
    pub const fn name(&self) -> &'static str {
        match self.kind {
            SavedKind::Project { .. } => "Annotated Screenshot",
            SavedKind::Plain | SavedKind::Pictures(_) => "Screenshot",
        }
    }

    /// What the popup points to, as a label and a path or several paths.
    pub fn subject(&self) -> (&'static str, String) {
        match &self.kind {
            SavedKind::Project { folder } => ("Folder", path_text(folder)),
            SavedKind::Plain | SavedKind::Pictures(_) => {
                let label = if self.pictures.len() > 1 { "Files" } else { "File" };
                (label, paths_text(&self.pictures))
            }
        }
    }

    /// Path of the first picture.
    pub fn first_path(&self) -> String {
        self.pictures.first().map(|path| path_text(path)).unwrap_or_default()
    }

    /// What has been saved and copied, for the popup.
    pub fn description(&self, clipboard: ClipboardFiles) -> String {
        let count = self.pictures.len();
        let text = match (&self.kind, clipboard) {
            (SavedKind::Plain, _) => "Image saved. File path copied to clipboard.",
            (SavedKind::Project { .. }, _) => {
                "Image and annotations JSON saved. Folder path copied to clipboard."
            }
            (SavedKind::Pictures(Delivery::Files), _) if count == 1 => {
                "Flattened PNG saved and copied to clipboard."
            }
            (SavedKind::Pictures(Delivery::PathOfFirst), _) if count == 1 => {
                "Flattened PNG saved. File path copied to clipboard."
            }
            (SavedKind::Pictures(Delivery::Files), ClipboardFiles::All) => {
                return format!("{count} flattened PNG(s) saved and copied to clipboard.");
            }
            (SavedKind::Pictures(Delivery::Files), ClipboardFiles::FirstAsPicture) => {
                return format!("{count} flattened PNG(s) saved. First image copied to clipboard.");
            }
            (SavedKind::Pictures(Delivery::PathOfFirst), _) => {
                return format!("{count} flattened PNG(s) saved. First file path copied to clipboard.");
            }
        };
        text.to_owned()
    }

    /// The end of the log line. It is empty when a path was copied, which is the usual case.
    pub fn clipboard_note(&self, clipboard: ClipboardFiles) -> String {
        if let Some(error) = &self.clipboard_error {
            return clipboard_error_note(error);
        }
        if self.kind != SavedKind::Pictures(Delivery::Files) {
            return String::new();
        }
        match (clipboard, self.pictures.len()) {
            (ClipboardFiles::All, 1) => " (image file copied to clipboard)".to_owned(),
            (ClipboardFiles::All, count) => format!(" ({count} image files copied to clipboard)"),
            (ClipboardFiles::FirstAsPicture, 1) => " (image copied to clipboard)".to_owned(),
            (ClipboardFiles::FirstAsPicture, _) => " (first image copied to clipboard)".to_owned(),
        }
    }
}

/// Why nothing, or only a part, was saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFailure {
    pub reason: String,
    /// Pictures that had been written before the failure. They stay.
    pub pictures: Vec<PathBuf>,
}

pub(crate) fn clipboard_error_note(error: &str) -> String {
    format!(" (clipboard failed: {error})")
}

pub(crate) fn path_text(path: &Path) -> String {
    path.display().to_string()
}

pub(crate) fn paths_text(paths: &[PathBuf]) -> String {
    paths.iter().map(|path| path_text(path)).collect::<Vec<_>>().join(", ")
}
