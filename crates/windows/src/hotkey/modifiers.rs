//! Modifier keys. The left and the right one count as the same.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT,
};

/// A set of modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Modifiers(u8);

impl Modifiers {
    pub(super) const NONE: Self = Self(0);
    pub(super) const CONTROL: Self = Self(1);
    pub(super) const ALT: Self = Self(1 << 1);
    pub(super) const SHIFT: Self = Self(1 << 2);
    pub(super) const WINDOWS: Self = Self(1 << 3);

    /// Everything that is held at this moment.
    pub(super) fn held(is_down: impl Fn(u16) -> bool) -> Self {
        // Only the Windows key has no code that stands for both sides.
        let keys = [
            (VK_CONTROL, Self::CONTROL),
            (VK_MENU, Self::ALT),
            (VK_SHIFT, Self::SHIFT),
            (VK_LWIN, Self::WINDOWS),
            (VK_RWIN, Self::WINDOWS),
        ];
        keys.into_iter().filter(|(key, _)| is_down(*key)).map(|(_, modifier)| modifier).collect()
    }

    /// The modifier that is held whenever this key is down.
    pub(super) const fn of_key(key: u16) -> Self {
        match key {
            VK_LCONTROL | VK_RCONTROL => Self::CONTROL,
            VK_LMENU | VK_RMENU => Self::ALT,
            VK_LSHIFT | VK_RSHIFT => Self::SHIFT,
            _ => Self::NONE,
        }
    }

    pub(super) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl FromIterator<Self> for Modifiers {
    fn from_iter<I: IntoIterator<Item = Self>>(modifiers: I) -> Self {
        Self(modifiers.into_iter().fold(0, |all, modifier| all | modifier.0))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::keyboard::means_down;
    use crate::recorded_system::load;

    /// The state of a key as Windows reports it. A key that has not been recorded is up.
    fn recorded_state(states: &Value, key: u16) -> i16 {
        states[key.to_string()].as_i64().map_or(0, |state| state as i16)
    }

    #[test]
    fn held_modifiers_are_recognized_as_recorded() {
        for case in load("hotkey_modifier_snapshot") {
            let expected: Modifiers = case
                .output
                .as_array()
                .unwrap()
                .iter()
                .map(|key| match key.as_u64().unwrap() as u16 {
                    VK_CONTROL => Modifiers::CONTROL,
                    VK_MENU => Modifiers::ALT,
                    VK_SHIFT => Modifiers::SHIFT,
                    VK_LWIN => Modifiers::WINDOWS,
                    other => panic!("unknown modifier {other}"),
                })
                .collect();
            let held = Modifiers::held(|key| means_down(recorded_state(&case.input, key)));
            assert_eq!(held, expected, "case {}: {}", case.index, case.input);
        }
    }
}
