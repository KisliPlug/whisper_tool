//! The state of the keys, and the key strokes that this program sends.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VK_INSERT, VK_MENU, keybd_event,
};

use crate::system_calls::{SystemCalls, last_error};

/// Whether the key is down at this moment.
pub(crate) fn is_down(key: u16) -> bool {
    // SAFETY: the call has no preconditions.
    means_down(unsafe { GetAsyncKeyState(key.into()) })
}

/// Only the sign counts. The lowest bit means "pressed since somebody asked", and that can be any program.
pub(crate) const fn means_down(state: i16) -> bool {
    state < 0
}

/// A key that goes down or comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyStroke {
    pub(crate) key: u16,
    pub(crate) is_up: bool,
}

impl KeyStroke {
    pub(crate) const fn down(key: u16) -> Self {
        Self { key, is_up: false }
    }

    pub(crate) const fn up(key: u16) -> Self {
        Self { key, is_up: true }
    }

    /// The event for this stroke. Terminals and programs that are web pages inside look at the scan code.
    pub(crate) const fn event(self, scan_code: u16) -> KeyEvent {
        // Insert shares its scan code with the 0 of the number pad. Only this flag tells them apart.
        let keyboard_part = if self.key == VK_INSERT { KEYEVENTF_EXTENDEDKEY } else { 0 };
        KeyEvent { key: self.key, scan_code, flags: self.direction() | keyboard_part }
    }

    const fn direction(self) -> u32 {
        if self.is_up { KEYEVENTF_KEYUP } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyEvent {
    /// 0 when a character is typed.
    pub(crate) key: u16,
    /// The number of the physical key, or the character.
    pub(crate) scan_code: u16,
    pub(crate) flags: u32,
}

/// The events that type one UTF-16 unit. The keyboard layout does not matter for them.
pub(crate) fn typed_unit(unit: u16) -> [KeyEvent; 2] {
    let event = |direction| KeyEvent { key: 0, scan_code: unit, flags: KEYEVENTF_UNICODE | direction };
    [event(0), event(KEYEVENTF_KEYUP)]
}

/// The system has not taken all events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rejection {
    pub(crate) accepted: u32,
    pub(crate) last_error: u32,
}

/// Sends key strokes to the window that has the focus.
pub(crate) trait Keyboard {
    fn scan_code(&self, key: u16) -> u16;

    fn send(&self, events: &[KeyEvent]) -> Result<(), Rejection>;

    /// The older way, which sometimes still works when `send` is refused. It does not tell whether it did.
    fn send_unchecked(&self, stroke: KeyStroke);
}

/// Windows lets only the program that got the last input change the window in front. This makes it us.
pub(crate) fn tap_alt(keyboard: &impl Keyboard) {
    keyboard.send_unchecked(KeyStroke::down(VK_MENU));
    keyboard.send_unchecked(KeyStroke::up(VK_MENU));
}

impl Keyboard for SystemCalls {
    fn scan_code(&self, key: u16) -> u16 {
        // SAFETY: the call has no preconditions.
        unsafe { MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC) as u16 }
    }

    fn send(&self, events: &[KeyEvent]) -> Result<(), Rejection> {
        let inputs: Vec<INPUT> = events.iter().copied().map(INPUT::from).collect();
        // SAFETY: the pointer and the count describe `inputs`, the size is the one of its elements.
        let accepted = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
        if accepted as usize == inputs.len() {
            Ok(())
        } else {
            Err(Rejection { accepted, last_error: last_error() })
        }
    }

    fn send_unchecked(&self, stroke: KeyStroke) {
        const SCAN_CODE: u8 = 0;
        // SAFETY: the call has no preconditions. Every key code fits into a byte.
        unsafe { keybd_event(stroke.key as u8, SCAN_CODE, stroke.direction(), 0) };
    }
}

impl From<KeyEvent> for INPUT {
    fn from(event: KeyEvent) -> Self {
        let keyboard = KEYBDINPUT {
            wVk: event.key,
            wScan: event.scan_code,
            dwFlags: event.flags,
            // The system fills in the time.
            time: 0,
            dwExtraInfo: 0,
        };
        Self { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: keyboard } }
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use serde_json::{Value, json};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::MOUSEINPUT;

    use super::*;
    use crate::recorded_system::{hexadecimal, load};

    #[test]
    fn structures_have_the_recorded_layout() {
        let layouts = [
            json!({"size": size_of::<KEYBDINPUT>(), "offsets": {
                "wVk": offset_of!(KEYBDINPUT, wVk),
                "wScan": offset_of!(KEYBDINPUT, wScan),
                "dwFlags": offset_of!(KEYBDINPUT, dwFlags),
                "time": offset_of!(KEYBDINPUT, time),
                "dwExtraInfo": offset_of!(KEYBDINPUT, dwExtraInfo),
            }}),
            json!({"size": size_of::<MOUSEINPUT>(), "offsets": {
                "dx": offset_of!(MOUSEINPUT, dx),
                "dy": offset_of!(MOUSEINPUT, dy),
                "mouseData": offset_of!(MOUSEINPUT, mouseData),
                "dwFlags": offset_of!(MOUSEINPUT, dwFlags),
                "time": offset_of!(MOUSEINPUT, time),
                "dwExtraInfo": offset_of!(MOUSEINPUT, dwExtraInfo),
            }}),
            json!({"size": size_of::<INPUT_0>(), "offsets": {
                "ki": offset_of!(INPUT_0, ki),
                "mi": offset_of!(INPUT_0, mi),
            }}),
            json!({"size": size_of::<INPUT>(), "offsets": {
                "type": offset_of!(INPUT, r#type),
                "union": offset_of!(INPUT, Anonymous),
            }}),
        ];
        for (case, layout) in load("struct_layouts").iter().zip(layouts) {
            assert_eq!(layout, case.output, "{}", case.input);
        }
    }

    /// The bytes that the system reads, with zeros where nothing is written.
    fn bytes(event: KeyEvent) -> Vec<u8> {
        let input = INPUT::from(event);
        // SAFETY: `from` has written this part of the union.
        let keyboard = unsafe { input.Anonymous.ki };
        let mut bytes = vec![0; size_of::<INPUT>()];
        let mut write = |offset: usize, field: &[u8]| {
            bytes[offset..offset + field.len()].copy_from_slice(field);
        };
        let union = offset_of!(INPUT, Anonymous);
        write(offset_of!(INPUT, r#type), &input.r#type.to_le_bytes());
        write(union + offset_of!(KEYBDINPUT, wVk), &keyboard.wVk.to_le_bytes());
        write(union + offset_of!(KEYBDINPUT, wScan), &keyboard.wScan.to_le_bytes());
        write(union + offset_of!(KEYBDINPUT, dwFlags), &keyboard.dwFlags.to_le_bytes());
        write(union + offset_of!(KEYBDINPUT, time), &keyboard.time.to_le_bytes());
        write(union + offset_of!(KEYBDINPUT, dwExtraInfo), &keyboard.dwExtraInfo.to_le_bytes());
        bytes
    }

    #[test]
    fn events_have_the_recorded_bytes() {
        let number = |value: &Value| value.as_u64().unwrap();
        let event = |recorded: &Value| KeyEvent {
            key: number(&recorded["wVk"]) as u16,
            scan_code: number(&recorded["wScan"]) as u16,
            flags: number(&recorded["dwFlags"]) as u32,
        };
        for case in load("send_paste").iter().chain(&load("type_text")) {
            for call in case.output["trace"].as_array().unwrap() {
                let Some(expected) = call["raw_hex"].as_str() else { continue };
                let events = call["events"].as_array().unwrap().iter().map(event);
                let sent: Vec<u8> = events.flat_map(bytes).collect();
                assert_eq!(hexadecimal(&sent), expected, "case {}: {}", case.index, case.input);
            }
        }
    }

    #[test]
    fn insert_is_not_the_zero_of_the_number_pad() {
        const INSERT_SCAN_CODE: u16 = 0x52;
        assert_eq!(KeyStroke::down(VK_INSERT).event(INSERT_SCAN_CODE).flags, KEYEVENTF_EXTENDEDKEY);
        let released = KeyStroke::up(VK_INSERT).event(INSERT_SCAN_CODE);
        assert_eq!(released.flags, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        assert_eq!(KeyStroke::down(VK_MENU).event(0x38).flags, 0);
    }

    #[test]
    fn units_are_the_recorded_ones() {
        for case in load("utf16_units") {
            let units: Value = case.input.as_str().unwrap().encode_utf16().map(Value::from).collect();
            assert_eq!(units, case.output, "case {}", case.index);
        }
    }
}
