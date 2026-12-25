//! How keys are called in `config.yaml`.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_CAPITAL, VK_F1, VK_F24, VK_INSERT, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_NUMLOCK, VK_PAUSE,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SCROLL,
};

use super::modifiers::Modifiers;

const NAMED_KEYS: [(&str, u16); 11] = [
    ("scroll lock", VK_SCROLL),
    ("pause", VK_PAUSE),
    ("insert", VK_INSERT),
    ("caps lock", VK_CAPITAL),
    ("num lock", VK_NUMLOCK),
    ("right ctrl", VK_RCONTROL),
    ("left ctrl", VK_LCONTROL),
    ("right alt", VK_RMENU),
    ("left alt", VK_LMENU),
    ("right shift", VK_RSHIFT),
    ("left shift", VK_LSHIFT),
];

const MODIFIERS: [(&str, Modifiers); 8] = [
    ("ctrl", Modifiers::CONTROL),
    ("control", Modifiers::CONTROL),
    ("alt", Modifiers::ALT),
    ("menu", Modifiers::ALT),
    ("shift", Modifiers::SHIFT),
    ("win", Modifiers::WINDOWS),
    ("super", Modifiers::WINDOWS),
    ("meta", Modifiers::WINDOWS),
];

/// The code of a key that can be used alone or together with modifiers.
pub(super) fn main_key(name: &str) -> Option<u16> {
    main_keys().find(|(known, _)| known == name).map(|(_, key)| key)
}

pub(super) fn modifier(name: &str) -> Option<Modifiers> {
    MODIFIERS.iter().find(|(known, _)| *known == name).map(|(_, modifier)| *modifier)
}

/// All names that [`main_key`] knows, for an error text.
pub(super) fn main_key_names() -> String {
    sorted_list(main_keys().map(|(name, _)| name))
}

/// All names that [`modifier`] knows, for an error text.
pub(super) fn modifier_names() -> String {
    sorted_list(MODIFIERS.iter().map(|(name, _)| (*name).to_owned()))
}

/// `f1` to `f24` and the keys with a name.
fn main_keys() -> impl Iterator<Item = (String, u16)> {
    let function_keys = (VK_F1..=VK_F24).map(|key| (format!("f{}", key - VK_F1 + 1), key));
    function_keys.chain(NAMED_KEYS.iter().map(|(name, key)| ((*name).to_owned(), *key)))
}

fn sorted_list(names: impl Iterator<Item = String>) -> String {
    let mut names: Vec<_> = names.collect();
    names.sort_unstable();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_readme_names_all_keys() {
        let readme = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
        assert!(readme.contains("- `f1` to `f24`, "));
        let names = NAMED_KEYS.iter().map(|(name, _)| name).chain(MODIFIERS.iter().map(|(name, _)| name));
        for name in names {
            assert!(readme.contains(&format!("`{name}`")), "{name}");
        }
    }
}
