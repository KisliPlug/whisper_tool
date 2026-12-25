//! How the user names a microphone: in `config.yaml`, in the tray menu and in the override file.

use crate::text::collapse_spaces;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DeviceReference {
    /// The device that the system uses at the moment.
    #[default]
    SystemDefault,
    /// Position in the device list. It changes when devices come and go.
    Index(i64),
    /// Part of a device name.
    Name(String),
}

impl DeviceReference {
    pub fn parse(text: &str) -> Self {
        let text = collapse_spaces(text);
        if matches!(text.to_lowercase().as_str(), "" | "default" | "none" | "null" | "auto") {
            return Self::SystemDefault;
        }
        let digits = text.strip_prefix('-').unwrap_or(&text);
        let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        match text.parse() {
            Ok(index) if is_number => Self::Index(index),
            _ => Self::Name(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_numbers_and_the_default_are_told_apart() {
        for text in ["", "  ", "default", " Default ", "NONE", "null", "auto"] {
            assert_eq!(DeviceReference::parse(text), DeviceReference::SystemDefault, "{text}");
        }
        for (text, index) in [("7", 7), (" 12 ", 12), ("007", 7), ("-3", -3)] {
            assert_eq!(DeviceReference::parse(text), DeviceReference::Index(index), "{text}");
        }
        for (text, name) in [("  HP\t320 ", "HP 320"), ("+5", "+5"), ("--5", "--5"), ("12.0", "12.0")] {
            assert_eq!(DeviceReference::parse(text), DeviceReference::Name(name.to_owned()), "{text}");
        }
    }
}
