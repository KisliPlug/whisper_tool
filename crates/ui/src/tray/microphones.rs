//! The submenu that lists the microphones.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use tool_core::tray::{MicrophoneChoice, MicrophoneMenu, MicrophoneName, TrayCommand};

use super::menu::{MenuAction, MenuEntry};

pub fn microphone_menu(menu: &MicrophoneMenu) -> Vec<MenuEntry> {
    let configured = menu.configured.as_deref().unwrap_or("system default");
    let follows_windows = menu.active == MicrophoneChoice::SystemDefault;
    let follows_config = menu.active == MicrophoneChoice::FromConfig;
    let mut entries = vec![
        choice("Follow Windows default".to_owned(), follows_windows, MicrophoneChoice::SystemDefault),
        choice(format!("Use config.yaml ({configured})"), follows_config, MicrophoneChoice::FromConfig),
        MenuEntry::Separator,
    ];
    entries.extend(device_entries(menu));
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::item("Refresh device list", MenuAction::Send(TrayCommand::RefreshMicrophones)));
    entries
}

/// Stands there until the first list arrives.
pub fn loading_menu() -> Vec<MenuEntry> {
    vec![MenuEntry::greyed_out("Loading...".to_owned())]
}

/// Tells whether the menu needs a new list of microphones.
#[derive(Default)]
pub struct ListAge {
    listed_at: Option<Instant>,
}

impl ListAge {
    const LIMIT: Duration = Duration::from_secs(15);

    pub fn list_arrived(&mut self, menu: &MicrophoneMenu) {
        // After an empty list the user plugs a microphone in and looks again.
        self.listed_at = menu.listed_at.filter(|_| !menu.devices.is_empty());
    }

    pub fn is_outdated(&self, now: Instant) -> bool {
        self.listed_at.is_none_or(|listed_at| now.duration_since(listed_at) >= Self::LIMIT)
    }
}

fn choice(text: String, checked: bool, choice: MicrophoneChoice) -> MenuEntry {
    let action = Some(MenuAction::Send(TrayCommand::ChooseMicrophone(choice)));
    MenuEntry::Item { text, checked, action }
}

fn device_entries(menu: &MicrophoneMenu) -> Vec<MenuEntry> {
    let names = distinct_names(&menu.devices);
    if names.is_empty() {
        return vec![MenuEntry::greyed_out("No microphones detected".to_owned())];
    }
    let default_name = menu.devices.iter().find(|device| device.is_default).map(|device| &device.name);
    let entry = |name: &str| {
        let is_default = default_name.is_some_and(|default_name| same_name(name, default_name));
        let suffix = if is_default { " (Windows default)" } else { "" };
        let is_active = matches!(&menu.active, MicrophoneChoice::Named(active) if same_name(active, name));
        choice(format!("{name}{suffix}"), is_active, MicrophoneChoice::Named(name.to_owned()))
    };
    names.into_iter().map(entry).collect()
}

/// Windows offers the same microphone through several audio interfaces.
fn distinct_names(devices: &[MicrophoneName]) -> Vec<&str> {
    let mut seen = HashSet::new();
    let names = devices.iter().map(|device| device.name.as_str()).filter(|name| !name.is_empty());
    names.filter(|name| seen.insert(name.to_lowercase())).collect()
}

fn same_name(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}
