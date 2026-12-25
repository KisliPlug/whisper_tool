//! What the menu of the icon offers.

use std::path::{Path, PathBuf};

use tool_core::tray::{TrayCommand, TrayStatus};

use super::status::menu_text;
use super::viewer::Place;

/// The files and folders that the menu opens.
#[derive(Clone, Debug)]
pub struct TrayPaths {
    pub logs_folder: PathBuf,
    pub output_folder: PathBuf,
    pub activity_log: PathBuf,
    pub stdout_log: PathBuf,
    pub stderr_log: PathBuf,
    pub tray_log: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Separator,
    Item {
        text: String,
        checked: bool,
        /// Without one the item is greyed out.
        action: Option<MenuAction>,
    },
    Submenu {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Open(Place),
    Send(TrayCommand),
}

impl MenuEntry {
    /// What happens when somebody chooses the entry.
    pub fn action(&self) -> Option<&MenuAction> {
        match self {
            Self::Item { action, .. } => action.as_ref(),
            Self::Separator | Self::Submenu { .. } => None,
        }
    }

    pub(super) fn item(text: &str, action: MenuAction) -> Self {
        Self::Item { text: text.to_owned(), checked: false, action: Some(action) }
    }

    pub(super) fn greyed_out(text: String) -> Self {
        Self::Item { text, checked: false, action: None }
    }
}

pub fn main_menu(status: TrayStatus, paths: &TrayPaths) -> Vec<MenuEntry> {
    let folder = |text, path: &Path| MenuEntry::item(text, MenuAction::Open(Place::Folder(path.to_owned())));
    let log = |text, path: &Path| MenuEntry::item(text, MenuAction::Open(Place::Log(path.to_owned())));
    let command = |text, command| MenuEntry::item(text, MenuAction::Send(command));
    vec![
        MenuEntry::greyed_out(menu_text(status)),
        folder("Open logs folder", &paths.logs_folder),
        folder("Open output folder", &paths.output_folder),
        MenuEntry::Separator,
        MenuEntry::Submenu { text: "Microphone".to_owned() },
        MenuEntry::Separator,
        log("Log: activity.log", &paths.activity_log),
        log("Log: whisper stdout", &paths.stdout_log),
        log("Log: whisper stderr", &paths.stderr_log),
        log("Log: tray", &paths.tray_log),
        MenuEntry::Separator,
        command("Restart Whisper", TrayCommand::Restart),
        command("Stop Whisper", TrayCommand::Stop),
    ]
}
