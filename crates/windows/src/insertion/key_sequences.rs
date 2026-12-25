//! Keys that put a text into the window that has the focus.

use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::insertion::NotSent;
use tool_core::stop_switch::StopSwitch;
use windows_sys::Win32::Foundation::ERROR_CANCELLED;

use crate::keyboard::{KeyStroke, Keyboard, Rejection, typed_unit};
use crate::paste_keys::PasteKeys;
use crate::system_calls::Pause;

/// Programs that get the whole combination at once see the main key before the modifier.
const PASTE_KEY_PAUSE: Duration = Duration::from_millis(12);
const UNCHECKED_KEY_PAUSE: Duration = Duration::from_millis(5);
const TYPING_PAUSE: Duration = Duration::from_millis(5);

/// Presses and releases the paste keys. Once begun, it is not interrupted: a modifier that stays down
/// would change everything the user types.
pub(super) fn press_paste_keys(
    system: &(impl Keyboard + Pause),
    keys: PasteKeys,
    log: &dyn ActivityLog,
) -> Result<(), NotSent> {
    let strokes = keys.strokes();
    let (count, last_error) = send_until_rejected(system, &strokes);
    let accepted = &strokes[..count];
    release_held_keys(system, accepted);
    let name = keys.name();
    log.info(&format!("PASTE_SEND   | hotkey={name} sent={count}/{} last_error={last_error}", strokes.len()));
    if accepted.contains(&KeyStroke::down(keys.main_key())) {
        // The window has pasted by now, whatever happened to the other keys. Again would mean twice.
        return Ok(());
    }
    for stroke in strokes {
        send_unchecked(system, stroke);
    }
    // Nobody can tell whether the second attempt has worked.
    Err(NotSent::Rejected { last_error })
}

/// Returns how many key strokes have been accepted, and the last error.
fn send_until_rejected(system: &(impl Keyboard + Pause), strokes: &[KeyStroke]) -> (usize, u32) {
    for (accepted, stroke) in strokes.iter().enumerate() {
        let result = system.send(&[stroke.event(system.scan_code(stroke.key))]);
        system.pause(PASTE_KEY_PAUSE);
        if let Err(rejection) = result {
            return (accepted, rejection.last_error);
        }
    }
    (strokes.len(), 0)
}

fn release_held_keys(system: &(impl Keyboard + Pause), accepted: &[KeyStroke]) {
    let is_held = |stroke: &&KeyStroke| !stroke.is_up && !accepted.contains(&KeyStroke::up(stroke.key));
    for stroke in accepted.iter().rev().filter(is_held) {
        send_unchecked(system, KeyStroke::up(stroke.key));
    }
}

fn send_unchecked(system: &(impl Keyboard + Pause), stroke: KeyStroke) {
    system.send_unchecked(stroke);
    system.pause(UNCHECKED_KEY_PAUSE);
}

/// Types the text as characters, so the keyboard layout does not matter. A line break is a character as
/// well, not the Enter key.
pub(super) fn type_text(
    system: &(impl Keyboard + Pause),
    text: &str,
    stopping: &StopSwitch,
    log: &dyn ActivityLog,
) -> Result<(), NotSent> {
    for unit in text.encode_utf16() {
        check_not_stopped(stopping, log)?;
        if let Err(Rejection { accepted, last_error }) = system.send(&typed_unit(unit)) {
            // Pasting instead would repeat what has already been typed.
            log.error(&format!(
                "PASTE_ERROR  | unicode typing failed: SendInput failed while typing text; \
                 sent={accepted} last_error={last_error}"
            ));
            return Err(NotSent::Rejected { last_error });
        }
        system.pause(TYPING_PAUSE);
    }
    Ok(())
}

pub(super) fn check_not_stopped(stopping: &StopSwitch, log: &dyn ActivityLog) -> Result<(), NotSent> {
    if stopping.is_stopped() {
        log.warning("PASTE_WARN   | program is ending; text copied");
        return Err(NotSent::Rejected { last_error: ERROR_CANCELLED });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        KEYEVENTF_EXTENDEDKEY, VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V,
    };

    use super::*;
    use crate::recorded_system::{RecordedSystem, load, logged, pause, recorded_trace, unchecked};

    fn press(scene: &Value) -> (Result<(), NotSent>, Vec<Value>) {
        let system = RecordedSystem::new(scene);
        let keys = PasteKeys::from_name(scene["hotkey"].as_str().unwrap()).unwrap();
        let result = press_paste_keys(&system, keys, &system.trace);
        (result, system.trace.entries())
    }

    fn rejected(last_error: u32) -> Result<(), NotSent> {
        Err(NotSent::Rejected { last_error })
    }

    /// The recorded program did not say which of the two Insert keys it means.
    fn with_extended_insert(mut trace: Vec<Value>) -> Vec<Value> {
        for entry in &mut trace {
            let Some(events) = entry.get_mut("events").and_then(Value::as_array_mut) else { continue };
            for event in events.iter_mut().filter(|event| event["wVk"] == VK_INSERT) {
                let flags = event["dwFlags"].as_u64().unwrap();
                event["dwFlags"] = json!(flags | u64::from(KEYEVENTF_EXTENDEDKEY));
            }
        }
        trace
    }

    #[test]
    fn paste_keys_are_sent_as_recorded() {
        for case in load("send_paste").iter().filter(|case| case.input.get("send_results").is_none()) {
            let (result, trace) = press(&case.input);
            assert_eq!(result, Ok(()), "{}", case.input);
            assert_eq!(trace, with_extended_insert(recorded_trace(case)), "{}", case.input);
        }
    }

    /// The recorded program sent the other keys nevertheless, for example `v` without Ctrl, and then all of
    /// them once more, which pasted twice.
    #[test]
    fn a_rejected_key_ends_the_sequence() {
        let cases = load("send_paste");
        let recorded = |index: usize| recorded_trace(&cases[index]);
        let release = [unchecked(KeyStroke::up(VK_CONTROL)), pause(5)];
        let nothing_sent = [logged("INFO", "PASTE_SEND   | hotkey=ctrl_v sent=0/4 last_error=5")];
        let expected = [
            // Nothing has been accepted: everything is sent in the older way.
            (3, rejected(5), [&recorded(3)[..2], &recorded(3)[12..]].concat()),
            (4, rejected(87), [&recorded(4)[..2], &recorded(4)[8..]].concat()),
            // Only Ctrl is still down: it is released, and the window has pasted already.
            (5, Ok(()), [&recorded(5)[..8], &release, &recorded(5)[8..9]].concat()),
            (6, rejected(5), [&recorded(6)[..2], &nothing_sent, &recorded(6)[9..]].concat()),
        ];
        for (index, result, trace) in expected {
            assert_eq!(press(&cases[index].input), (result, trace), "case {index}");
        }
    }

    #[test]
    fn modifiers_do_not_stay_down_when_the_main_key_is_rejected() {
        let (result, trace) =
            press(&json!({"hotkey": "ctrl_shift_v", "send_results": [1, 1, 0], "last_error": 5}));
        assert_eq!(result, rejected(5));
        let released: Vec<Value> = [VK_SHIFT, VK_CONTROL]
            .into_iter()
            .flat_map(|key| [unchecked(KeyStroke::up(key)), pause(5)])
            .collect();
        let accepted_and_rejected = 3 * 2;
        assert_eq!(trace[accepted_and_rejected..][..4], released);
        assert_eq!(trace[10], logged("INFO", "PASTE_SEND   | hotkey=ctrl_shift_v sent=2/6 last_error=5"));
        assert_eq!(trace[11], unchecked(KeyStroke::down(VK_CONTROL)));
        assert_eq!(trace.iter().filter(|entry| **entry == unchecked(KeyStroke::down(VK_V))).count(), 1);
    }

    #[test]
    fn text_is_typed_as_recorded() {
        for case in load("type_text") {
            if case.input["char_delay"] == 0 {
                // The pause was a parameter that nobody used.
                continue;
            }
            let system = RecordedSystem::new(&case.input);
            let text = case.input["text"].as_str().unwrap();
            let result = type_text(&system, text, &StopSwitch::new(), &system.trace);
            let mut expected = recorded_trace(&case);
            match case.output["result"]["error"]["message"].as_str() {
                None => assert_eq!(result, Ok(()), "{}", case.input),
                Some(message) => {
                    expected
                        .push(logged("ERROR", &format!("PASTE_ERROR  | unicode typing failed: {message}")));
                    let last_error = case.input["last_error"].as_u64().unwrap() as u32;
                    assert_eq!(result, rejected(last_error), "{}", case.input);
                }
            }
            assert_eq!(system.trace.entries(), expected, "{}", case.input);
        }
    }
}
