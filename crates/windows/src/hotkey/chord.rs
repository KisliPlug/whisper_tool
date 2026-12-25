//! One key together with the modifiers that have to be held.

use super::error::HotkeyError;
use super::modifiers::Modifiers;
use super::names;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chord {
    pub(super) key: u16,
    modifiers: Modifiers,
}

impl Chord {
    /// Reads a hotkey such as `ctrl+shift+f17`: the last name is the main key, all others are modifiers.
    ///
    /// Spaces, upper case and superfluous `+` do not matter.
    pub(super) fn parse(hotkey: &str) -> Result<Self, HotkeyError> {
        let hotkey_text = || hotkey.to_owned();
        let parts: Vec<String> = hotkey
            .split('+')
            .map(|part| part.trim().to_lowercase())
            .filter(|part| !part.is_empty())
            .collect();
        let Some((main_key, modifiers)) = parts.split_last() else {
            return Err(HotkeyError::Empty { hotkey: hotkey_text() });
        };
        let key = names::main_key(main_key)
            .ok_or_else(|| HotkeyError::UnknownKey { key: main_key.clone(), hotkey: hotkey_text() })?;
        let modifier = |name: &String| {
            names::modifier(name)
                .ok_or_else(|| HotkeyError::UnknownModifier { modifier: name.clone(), hotkey: hotkey_text() })
        };
        let modifiers = modifiers.iter().map(modifier).collect::<Result<_, _>>()?;
        Ok(Self { key, modifiers })
    }

    /// Whether the main key triggers this chord while exactly these modifiers are held.
    ///
    /// The main key can be a modifier itself, for example `right ctrl`. It is then held whenever the chord
    /// is pressed, so it must not count.
    pub(super) fn matches(self, held: Modifiers) -> bool {
        let own = Modifiers::of_key(self.key);
        self.modifiers.without(own) == held.without(own)
    }

    /// Whether one and the same press would trigger both.
    pub(super) fn is_same_press(self, other: Self) -> bool {
        self.key == other.key && self.matches(other.modifiers)
    }
}
