//! The submenu with the microphones.

use std::time::{Duration, Instant};

use serde_json::Value;
use tool_core::tray::{MicrophoneChoice, MicrophoneMenu, MicrophoneName, TrayCommand};
use tool_fixtures::Case;
use tool_ui::tray::menu::{MenuAction, MenuEntry};
use tool_ui::tray::microphones::{ListAge, microphone_menu};

use crate::replay::support::{is_changed, item_look, list, load, number, recorded_item_look, text};

/// The menu for the devices and the override of a recorded input.
fn menu_for(input: &Value, configured: Option<&str>) -> Vec<MenuEntry> {
    let device = |device: &Value| MicrophoneName {
        name: text(&device["name"]).to_owned(),
        is_default: device["is_default"] == true,
    };
    // The application knows what the text in the file means.
    let active = match input["override"].as_str() {
        None => MicrophoneChoice::FromConfig,
        Some(name) if name.eq_ignore_ascii_case("default") => MicrophoneChoice::SystemDefault,
        Some(name) => MicrophoneChoice::Named(name.to_owned()),
    };
    microphone_menu(&MicrophoneMenu {
        devices: list(&input["devices"]).iter().map(device).collect(),
        listed_at: None,
        active,
        configured: configured.map(str::to_owned),
    })
}

/// The application takes the configured name from its configuration, this test from the recorded item.
fn configured_name(item: &str) -> Option<&str> {
    let name = item.strip_prefix("Use config.yaml (").unwrap().strip_suffix(')').unwrap();
    Some(name).filter(|name| !["null", "system default"].contains(name))
}

const NO_NAME: &str = "a configuration without a microphone reads `system default` instead of `null`";
const CHANGED_MENUS: &[(usize, &str)] = &[(0, NO_NAME), (1, NO_NAME), (3, NO_NAME)];

#[test]
fn microphones_are_listed_as_recorded() {
    for Case { index, input, output } in load("microphone_menu") {
        let mut recorded: Vec<_> = list(&output["menu"]).iter().map(recorded_item_look).collect();
        let menu = menu_for(&input, configured_name(&recorded[1].0));
        if is_changed(index, CHANGED_MENUS) {
            assert_eq!(recorded[1].0, "Use config.yaml (null)", "case {index}");
            recorded[1].0 = "Use config.yaml (system default)".to_owned();
        }
        assert_eq!(menu.iter().map(item_look).collect::<Vec<_>>(), recorded, "case {index}");
    }
}

#[test]
fn a_click_chooses_the_recorded_microphone() {
    let menu = menu_for(&load("microphone_menu").pop().unwrap().input, Some("3"));
    for Case { input, output, .. } in load("microphone_menu_clicks") {
        let clicked = menu.iter().find(|entry| item_look(entry).0 == text(&input)).unwrap();
        let choice = match output["override_after"].as_str() {
            None => MicrophoneChoice::FromConfig,
            Some("default") => MicrophoneChoice::SystemDefault,
            Some(name) => MicrophoneChoice::Named(name.to_owned()),
        };
        let action = MenuAction::Send(TrayCommand::ChooseMicrophone(choice));
        assert_eq!(clicked.action(), Some(&action), "{input}");
    }
}

/// After it the user plugs a microphone in and looks again.
const CHANGED_LISTS: &[(usize, &str)] = &[(2, "an empty list is outdated at once")];

#[test]
fn outdated_lists_are_requested_again_as_recorded() {
    let start = Instant::now();
    for Case { index, output, .. } in load("microphone_list_cache") {
        let mut age = ListAge::default();
        for step in list(&output["steps"]) {
            let now = start + Duration::from_secs_f64(number(&step["at_s"]));
            let is_requested = step["refresh"] == true || age.is_outdated(now);
            let expected = step["listed_again"] == true || is_changed(index, CHANGED_LISTS);
            assert_eq!(is_requested, expected, "case {index}: {step}");
            if is_requested {
                let device = MicrophoneName { name: "HP 320".to_owned(), is_default: false };
                age.list_arrived(&MicrophoneMenu {
                    devices: vec![device; number(&step["device_count"]) as usize],
                    listed_at: Some(now),
                    active: MicrophoneChoice::FromConfig,
                    configured: None,
                });
            }
        }
    }
}
