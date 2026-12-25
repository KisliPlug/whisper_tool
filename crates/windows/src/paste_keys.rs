//! The key combinations that paste.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V};

use crate::keyboard::KeyStroke;

/// Not every window accepts every combination: in many terminals `ctrl_v` does something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PasteKeys {
    ShiftInsert,
    ControlV,
    ControlShiftV,
}

impl PasteKeys {
    /// Finds the combination by its name in `config.yaml`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::ShiftInsert, Self::ControlV, Self::ControlShiftV].into_iter().find(|keys| keys.name() == name)
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ShiftInsert => "shift_insert",
            Self::ControlV => "ctrl_v",
            Self::ControlShiftV => "ctrl_shift_v",
        }
    }

    /// The window pastes when this key goes down.
    pub(crate) const fn main_key(self) -> u16 {
        match self {
            Self::ShiftInsert => VK_INSERT,
            Self::ControlV | Self::ControlShiftV => VK_V,
        }
    }

    const fn modifiers(self) -> &'static [u16] {
        match self {
            Self::ShiftInsert => &[VK_SHIFT],
            Self::ControlV => &[VK_CONTROL],
            Self::ControlShiftV => &[VK_CONTROL, VK_SHIFT],
        }
    }

    pub(crate) fn strokes(self) -> Vec<KeyStroke> {
        chord(self.modifiers(), self.main_key())
    }
}

/// All keys go down one after another and come up in reverse order.
fn chord(modifiers: &[u16], main_key: u16) -> Vec<KeyStroke> {
    let keys = || modifiers.iter().copied().chain([main_key]);
    keys().map(KeyStroke::down).chain(keys().rev().map(KeyStroke::up)).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::recorded_system::load;

    fn recorded_form(strokes: &[KeyStroke]) -> Value {
        strokes.iter().map(|stroke| json!({"vk": stroke.key, "keyup": stroke.is_up})).collect()
    }

    #[test]
    fn chords_are_pressed_and_released_as_recorded() {
        for case in load("chord_sequence") {
            let number = |value: &Value| value.as_u64().unwrap() as u16;
            let modifiers: Vec<u16> = case.input["mod_vks"].as_array().unwrap().iter().map(number).collect();
            let strokes = chord(&modifiers, number(&case.input["key_vk"]));
            assert_eq!(recorded_form(&strokes), case.output, "case {}", case.index);
        }
    }

    /// Other names used to mean `ctrl_v` without a word.
    const VALID_NAMES: usize = 3;

    #[test]
    fn known_names_give_the_recorded_strokes() {
        for case in load("paste_hotkey_chords").into_iter().take(VALID_NAMES) {
            let keys = PasteKeys::from_name(case.input.as_str().unwrap()).unwrap();
            assert_eq!(keys.name(), case.input);
            assert_eq!(recorded_form(&keys.strokes()), case.output["sequence"], "case {}", case.index);
        }
    }

    #[test]
    fn other_names_are_refused() {
        for case in load("paste_hotkey_chords").into_iter().skip(VALID_NAMES) {
            assert_eq!(PasteKeys::from_name(case.input.as_str().unwrap()), None, "case {}", case.index);
        }
    }
}
