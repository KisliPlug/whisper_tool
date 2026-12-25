//! Reads recorded cases.

use serde_json::Value;
use tool_core::notification::Notification;
use tool_core::recording_mode::RecordingMode;
use tool_fixtures::Case;
use tool_ui::overlay::fonts::Fonts;
use tool_ui::overlay::layout::{Size, WindowLayout};
use tool_ui::overlay::{indicator, popup};
use tool_ui::tray::menu::MenuEntry;

pub(crate) fn load(name: &str) -> Vec<Case> {
    tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name)
}

/// Replays a file of this crate.
pub(crate) fn replay(name: &str, changed: &[(usize, &str)], check: impl FnMut(Case)) {
    tool_fixtures::replay(env!("CARGO_MANIFEST_DIR"), name, changed, check);
}

pub(crate) fn is_changed(case: usize, changed: &[(usize, &str)]) -> bool {
    changed.iter().any(|(index, _reason)| *index == case)
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

pub(crate) fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

pub(crate) fn whole_number(value: &Value) -> i32 {
    value.as_i64().unwrap().try_into().unwrap()
}

/// A list of width and height.
pub(crate) fn size(value: &Value) -> Size {
    Size { width: whole_number(&value[0]), height: whole_number(&value[1]) }
}

/// The window that belongs to an input. Only the recording indicator has a mode.
pub(crate) fn layout_of(input: &Value, fonts: &Fonts) -> WindowLayout {
    let mode = match input["mode"].as_str() {
        Some("voice") => RecordingMode::Voice,
        Some("command") => RecordingMode::Command,
        Some(other) => panic!("unknown mode {other}"),
        None => return popup::layout(fonts, &notification(input)),
    };
    indicator::layout(fonts, mode, input["device_label"].as_str())
}

fn notification(input: &Value) -> Notification {
    let optional = |key: &str| input[key].as_str().map(str::to_owned);
    Notification {
        title: text(&input["title"]).to_owned(),
        message: text(&input["message"]).to_owned(),
        succeeded: input["ok"].as_bool().unwrap(),
        subject_label: optional("subject_label"),
        subject: optional("subject"),
        detail: optional("detail"),
        lifetime: None,
    }
}

/// Text, check mark, and whether somebody can choose the item. A separator has none of it.
pub(crate) type ItemLook = (String, bool, bool);

pub(crate) fn item_look(entry: &MenuEntry) -> ItemLook {
    match entry {
        MenuEntry::Separator => ItemLook::default(),
        MenuEntry::Submenu { text } => (text.clone(), false, true),
        MenuEntry::Item { text, checked, action } => (text.clone(), *checked, action.is_some()),
    }
}

pub(crate) fn recorded_item_look(item: &Value) -> ItemLook {
    let text = item["text"].as_str().unwrap_or_default();
    (text.to_owned(), item["checked"] == true, item["enabled"] == true)
}
