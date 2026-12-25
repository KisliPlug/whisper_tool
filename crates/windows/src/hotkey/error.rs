//! What can be wrong with a hotkey, in the words that the user reads.

use thiserror::Error;
use tool_core::hotkey_event::Mode;
use tool_core::text::quoted;

use super::names::{main_key_names, modifier_names};

/// `hotkey` is always the text from `config.yaml`, not its cleaned form, so that it can be found there.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum HotkeyError {
    #[error("empty hotkey spec: {}", quoted(.hotkey))]
    Empty { hotkey: String },

    #[error("Unknown main key {} in {}. Supported: {}", quoted(.key), quoted(.hotkey), main_key_names())]
    UnknownKey { key: String, hotkey: String },

    #[error(
        "Unknown modifier {} in {}. Supported modifiers: {}",
        quoted(.modifier), quoted(.hotkey), modifier_names()
    )]
    UnknownModifier { modifier: String, hotkey: String },

    #[error(
        "Hotkey conflict: {} is already bound to {} (mode={})",
        quoted(.hotkey), quoted(.existing), mode_name(*.mode)
    )]
    Conflict { hotkey: String, existing: String, mode: Mode },

    /// Every paste would trigger the hotkey.
    #[error(
        "Hotkey conflict: {} is pressed by this program itself when it pastes with {}",
        quoted(.hotkey), quoted(.paste_hotkey)
    )]
    PressedByPasting { hotkey: String, paste_hotkey: String },
}

const fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Hold => "hold",
        Mode::Toggle => "toggle",
    }
}
