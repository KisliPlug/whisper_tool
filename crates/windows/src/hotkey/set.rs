//! All hotkeys of the program and what a key press means for them.

use tool_core::config::InsertMode;
use tool_core::hotkey_event::{Edge, HotkeyEvent, Mode};
use tool_core::insertion::InsertOptions;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LCONTROL, VK_LSHIFT, VK_SHIFT};

use super::chord::Chord;
use super::error::HotkeyError;
use super::modifiers::Modifiers;
use crate::paste_keys::PasteKeys;

#[derive(Default)]
pub struct HotkeySet {
    bindings: Vec<Binding>,
    /// In the order of their first binding. Events of the same moment are reported in this order.
    keys: Vec<MainKey>,
    /// What this program presses itself.
    paste_keys: Option<PasteKeys>,
}

struct Binding {
    /// As written in the configuration.
    hotkey: String,
    chord: Chord,
    mode: Mode,
}

struct MainKey {
    code: u16,
    state: KeyState,
}

#[derive(Clone, Copy)]
enum KeyState {
    Up,
    /// Down, but no hotkey has these modifiers. That stays so until the key comes up.
    Ignored,
    /// Down for this binding, whatever happens to the modifiers in the meantime.
    Armed(usize),
}

impl HotkeySet {
    /// Refuses hotkeys that pasting would trigger. Call it before the first [`bind`](Self::bind).
    ///
    /// A wrong `paste_hotkey` changes nothing here: [`text_output`](crate::text_output) reports it.
    pub fn reserve_paste_keys(&mut self, options: &InsertOptions) {
        self.paste_keys = match options.mode {
            InsertMode::Clipboard => PasteKeys::from_name(&options.paste_hotkey),
            InsertMode::Typing => None,
        };
    }

    /// Adds a hotkey such as `ctrl+f17`. The events refer to it by the number that is returned.
    pub fn bind(&mut self, hotkey: &str, mode: Mode) -> Result<usize, HotkeyError> {
        let chord = Chord::parse(hotkey)?;
        self.check_conflicts(hotkey, chord)?;
        if !self.keys.iter().any(|key| key.code == chord.key) {
            self.keys.push(MainKey { code: chord.key, state: KeyState::Up });
        }
        self.bindings.push(Binding { hotkey: hotkey.to_owned(), chord, mode });
        Ok(self.bindings.len() - 1)
    }

    /// Looks at all keys once and reports what has changed since the last time.
    pub fn poll(&mut self, is_down: impl Fn(u16) -> bool) -> Vec<HotkeyEvent> {
        let held = Modifiers::held(&is_down);
        let bindings = &self.bindings;
        self.keys.iter_mut().filter_map(|key| key.update(is_down(key.code), held, bindings)).collect()
    }

    fn check_conflicts(&self, hotkey: &str, chord: Chord) -> Result<(), HotkeyError> {
        if let Some(existing) = self.bindings.iter().find(|binding| binding.chord.is_same_press(chord)) {
            return Err(HotkeyError::Conflict {
                hotkey: hotkey.to_owned(),
                existing: existing.hotkey.clone(),
                mode: existing.mode,
            });
        }
        match self.paste_keys {
            Some(paste_keys) if is_pressed_by(chord, paste_keys) => Err(HotkeyError::PressedByPasting {
                hotkey: hotkey.to_owned(),
                paste_hotkey: paste_keys.name().to_owned(),
            }),
            _ => Ok(()),
        }
    }
}

impl MainKey {
    fn update(&mut self, is_down: bool, held: Modifiers, bindings: &[Binding]) -> Option<HotkeyEvent> {
        match (self.state, is_down) {
            (KeyState::Up, true) => self.arm(held, bindings),
            (KeyState::Armed(binding), false) => {
                self.state = KeyState::Up;
                let is_hold = bindings[binding].mode == Mode::Hold;
                is_hold.then_some(HotkeyEvent { binding, edge: Edge::Release })
            }
            (KeyState::Ignored, false) => {
                self.state = KeyState::Up;
                None
            }
            (KeyState::Up, false) | (KeyState::Ignored | KeyState::Armed(_), true) => None,
        }
    }

    /// Decides once per press which binding it belongs to.
    fn arm(&mut self, held: Modifiers, bindings: &[Binding]) -> Option<HotkeyEvent> {
        let is_meant = |binding: &Binding| binding.chord.key == self.code && binding.chord.matches(held);
        let binding = bindings.iter().position(is_meant);
        self.state = binding.map_or(KeyState::Ignored, KeyState::Armed);
        let binding = binding?;
        let edge = match bindings[binding].mode {
            Mode::Hold => Edge::Press,
            Mode::Toggle => Edge::Tap,
        };
        Some(HotkeyEvent { binding, edge })
    }
}

/// Whether the hotkey is complete at any moment while the paste keys go down and up.
///
/// Every moment counts for itself, because the poller does not see all of them.
fn is_pressed_by(chord: Chord, paste_keys: PasteKeys) -> bool {
    let mut held = Vec::new();
    paste_keys.strokes().into_iter().any(|stroke| {
        if stroke.is_up {
            held.retain(|key| *key != stroke.key);
        } else {
            held.push(stroke.key);
        }
        let is_down = |key| held.contains(&without_side(key));
        is_down(chord.key) && chord.matches(Modifiers::held(is_down))
    })
}

/// The key that has to be sent so that this one is reported as down.
///
/// Windows takes a modifier that is sent without a side for the left one.
const fn without_side(key: u16) -> u16 {
    match key {
        VK_LCONTROL => VK_CONTROL,
        VK_LSHIFT => VK_SHIFT,
        _ => key,
    }
}
