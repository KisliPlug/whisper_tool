//! Hotkeys as the configuration writes them, and what key presses do with them.
#![cfg(windows)]

use serde_json::Value;
use tool_core::config::InsertMode;
use tool_core::hotkey_event::{Edge, HotkeyEvent, Mode};
use tool_core::insertion::InsertOptions;
use tool_windows::hotkey::HotkeySet;

const SHIFT: u16 = 0x10;
const CONTROL: u16 = 0x11;
const ALT: u16 = 0x12;
const LEFT_WINDOWS: u16 = 0x5b;
const MODIFIER_KEYS: [u16; 4] = [SHIFT, CONTROL, ALT, LEFT_WINDOWS];

/// The modifier that Windows reports together with its left or right key.
fn modifier_of(key: u16) -> Option<u16> {
    match key {
        0xa0 | 0xa1 => Some(SHIFT),
        0xa2 | 0xa3 => Some(CONTROL),
        0xa4 | 0xa5 => Some(ALT),
        _ => None,
    }
}

fn load(name: &str) -> Vec<tool_fixtures::Case> {
    tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name)
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn key(value: &Value) -> u16 {
    value.as_u64().and_then(|key| u16::try_from(key).ok()).expect("a key")
}

fn keys(value: &Value) -> Vec<u16> {
    list(value).iter().map(key).collect()
}

fn mode(value: &Value) -> Mode {
    match text(value) {
        "hold" => Mode::Hold,
        "toggle" => Mode::Toggle,
        other => panic!("unknown mode {other}"),
    }
}

/// Presses the main key together with every possible combination of modifiers.
fn assert_only_these_keys_trigger(hotkeys: &mut HotkeySet, main_key: u16, modifiers: &[u16]) {
    let own_modifier = modifier_of(main_key);
    let foreign = |held: &[u16]| -> Vec<u16> {
        held.iter().copied().filter(|modifier| Some(*modifier) != own_modifier).collect()
    };
    for combination in 0..1_u8 << MODIFIER_KEYS.len() {
        let chosen = MODIFIER_KEYS.iter().enumerate().filter(|(bit, _)| (combination >> bit) & 1 == 1);
        let held: Vec<u16> = chosen.map(|(_, modifier)| *modifier).collect();
        let events = hotkeys.poll(|key| key == main_key || held.contains(&key));
        assert_eq!(!events.is_empty(), foreign(&held) == foreign(modifiers), "{main_key:#x} with {held:x?}");
        assert!(hotkeys.poll(|key| key != main_key).is_empty(), "{main_key:#x} is the only key that is up");
    }
}

#[test]
fn hotkeys_are_read_as_recorded() {
    for case in load("hotkey_resolve") {
        let mut hotkeys = HotkeySet::default();
        let bound = hotkeys.bind(text(&case.input), Mode::Toggle);
        if let Some(error) = case.output.get("error") {
            assert_eq!(bound.unwrap_err().to_string(), text(&error["message"]), "case {}", case.index);
            continue;
        }
        assert_eq!(bound, Ok(0), "case {}", case.index);
        let chord = &case.output["ok"];
        assert_only_these_keys_trigger(&mut hotkeys, key(&chord["main_vk"]), &keys(&chord["mod_vks"]));
    }
}

#[test]
fn conflicts_are_reported_as_recorded() {
    for case in load("hotkey_register") {
        let mut hotkeys = HotkeySet::default();
        let bindings = list(&case.input);
        let numbers: Result<Vec<usize>, String> = bindings
            .iter()
            .map(|binding| {
                hotkeys.bind(text(&binding[1]), mode(&binding[0])).map_err(|error| error.to_string())
            })
            .collect();
        let expected = match case.output.get("error") {
            Some(error) => Err(text(&error["message"]).to_owned()),
            None => Ok((0..bindings.len()).collect()),
        };
        assert_eq!(numbers, expected, "case {}", case.index);
    }
}

/// An event: the number of the look at the keyboard that found it, the hotkey and what happened to it.
type Seen = (u64, String, Edge);

fn seen(look: u64, hotkey: &str, edge: Edge) -> Seen {
    (look, hotkey.to_owned(), edge)
}

/// Shows the recorded keys to the hotkeys, one look after another.
fn events_of(input: &Value) -> Vec<Seen> {
    let mut hotkeys = HotkeySet::default();
    let bindings = list(&input["bindings"]);
    for binding in bindings {
        hotkeys.bind(text(&binding[1]), mode(&binding[0])).expect("a valid hotkey");
    }
    let mut events = Vec::new();
    for (look, down) in (0..).zip(list(&input["frames"]).iter().map(keys)) {
        let found = hotkeys.poll(|key| down.contains(&key));
        let named = |event: HotkeyEvent| seen(look, text(&bindings[event.binding][1]), event.edge);
        events.extend(found.into_iter().map(named));
    }
    events
}

fn recorded_events(output: &Value) -> Vec<Seen> {
    let recorded = |event: &Value| {
        let edge = match text(&event["event"]) {
            "press" => Edge::Press,
            "release" => Edge::Release,
            "tap" => Edge::Tap,
            other => panic!("unknown event {other}"),
        };
        seen(event["frame"].as_u64().expect("a number"), text(&event["hotkey"]), edge)
    };
    list(&output["events"]).iter().map(recorded).collect()
}

/// Cases with another result than the recorded one.
const CHANGED: &[(usize, &str)] = &[
    (14, "a modifier key alone used to be accepted as a hotkey but never triggered it"),
    (16, "the same for a key that is held"),
];

#[test]
fn key_presses_trigger_the_recorded_events() {
    tool_fixtures::replay(env!("CARGO_MANIFEST_DIR"), "hotkey_manager_trace", CHANGED, |case| {
        let events = events_of(&case.input);
        assert_eq!(events, recorded_events(&case.output), "case {}: {}", case.index, case.input["name"]);
    });
}

#[test]
fn a_modifier_key_works_as_a_hotkey() {
    let cases = load("hotkey_manager_trace");
    let events = |index: usize| events_of(&cases[index].input);
    assert_eq!(events(14), [seen(1, "right ctrl", Edge::Tap)]);
    assert_eq!(events(16), [seen(1, "left shift", Edge::Press), seen(3, "left shift", Edge::Release)]);
}

#[test]
fn a_modifier_key_conflicts_with_its_longer_form() {
    let mut hotkeys = HotkeySet::default();
    hotkeys.bind("right ctrl", Mode::Hold).unwrap();
    let error = hotkeys.bind("ctrl+right ctrl", Mode::Toggle).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Hotkey conflict: 'ctrl+right ctrl' is already bound to 'right ctrl' (mode=hold)"
    );
}

fn hotkeys_beside(mode: InsertMode, paste_hotkey: &str) -> HotkeySet {
    let mut hotkeys = HotkeySet::default();
    hotkeys.reserve_paste_keys(&InsertOptions { mode, paste_hotkey: paste_hotkey.to_owned() });
    hotkeys
}

#[test]
fn hotkeys_that_pasting_would_trigger_are_refused() {
    let refused: [(&str, &[&str]); 3] = [
        ("shift_insert", &["shift+insert", "left shift", "shift+left shift"]),
        ("ctrl_v", &["left ctrl", "ctrl+left ctrl"]),
        ("ctrl_shift_v", &["left ctrl", "shift+left ctrl", "ctrl+left shift"]),
    ];
    for (paste_hotkey, refused) in refused {
        for hotkey in refused {
            let error =
                hotkeys_beside(InsertMode::Clipboard, paste_hotkey).bind(hotkey, Mode::Toggle).unwrap_err();
            let expected = format!(
                "Hotkey conflict: '{hotkey}' is pressed by this program itself \
                 when it pastes with '{paste_hotkey}'"
            );
            assert_eq!(error.to_string(), expected);
        }
    }
}

#[test]
fn other_hotkeys_are_accepted_beside_the_paste_keys() {
    let accepted: [(InsertMode, &str, &[&str]); 5] = [
        (InsertMode::Clipboard, "shift_insert", &["insert", "ctrl+shift+insert", "right shift", "left ctrl"]),
        (InsertMode::Clipboard, "ctrl_v", &["shift+insert", "right ctrl", "left shift", "shift+left ctrl"]),
        (InsertMode::Clipboard, "ctrl_shift_v", &["f21", "ctrl+f17", "alt+left ctrl", "left shift"]),
        (InsertMode::Clipboard, "unknown", &["shift+insert", "left ctrl"]),
        (InsertMode::Typing, "shift_insert", &["shift+insert", "left shift"]),
    ];
    for (mode, paste_hotkey, accepted) in accepted {
        let mut hotkeys = hotkeys_beside(mode, paste_hotkey);
        for hotkey in accepted {
            assert!(hotkeys.bind(hotkey, Mode::Toggle).is_ok(), "{hotkey} beside {paste_hotkey}");
        }
    }
}
