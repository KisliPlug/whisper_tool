//! The steps from a text to its arrival in the window.

use std::time::Duration;

use tool_core::config::InsertMode;
use tool_core::insertion::{InsertOutcome, NotSent, WindowId};
use tool_os::error_text;

use super::Context;
use super::delivery::Delivery;
use super::input_desktop::{DesktopCalls, InputDesktop};
use super::key_sequences::{check_not_stopped, press_paste_keys, type_text};
use super::target_window::{self, WindowCalls};
use crate::keyboard::Keyboard;
use crate::system_calls::Pause;

const COPY_PAUSE: Duration = Duration::from_millis(20);
/// The window needs a moment to handle the keys. Only then may the focus or the clipboard change.
const ARRIVAL_PAUSE: Duration = Duration::from_millis(50);

/// Belongs to one thread, because the desktop does.
pub(super) struct Inserter<S> {
    system: S,
    context: Context,
    desktop: InputDesktop,
}

impl<S: Keyboard + WindowCalls + DesktopCalls + Pause> Inserter<S> {
    pub(super) fn new(system: S, context: Context) -> Self {
        Self { system, context, desktop: InputDesktop::default() }
    }

    /// Copies the text first: whatever goes wrong afterwards, the user can still paste it by hand.
    pub(super) fn insert(&mut self, delivery: &Delivery) -> InsertOutcome {
        if delivery.text.is_empty() {
            return InsertOutcome::Failed("there is no text".to_owned());
        }
        let log = &*self.context.log;
        self.desktop.follow(&self.system, log);
        if let Err(reason) = self.copy(&delivery.text) {
            log.error(&format!("PASTE_ERROR  | paste_now failed: {reason}"));
            return InsertOutcome::Failed(reason);
        }
        delivery.note_copied();
        self.system.pause(COPY_PAUSE);
        match self.send(delivery) {
            Ok(()) => InsertOutcome::Sent,
            Err(reason) => InsertOutcome::CopiedOnly(reason),
        }
    }

    fn copy(&self, text: &str) -> Result<(), String> {
        let writer = self.context.clipboard.writer().map_err(|error| error_text(&error))?;
        writer.write_text(text).map_err(|error| error.to_string())
    }

    fn send(&self, delivery: &Delivery) -> Result<(), NotSent> {
        let Context { log, mode, paste_keys, stopping, .. } = &self.context;
        if !self.brought_to_front(delivery.target) {
            log.warning("PASTE_WARN   | original target unavailable; text copied");
            return Err(NotSent::TargetLost);
        }
        check_not_stopped(stopping, &**log)?;
        if !delivery.begin_keys() {
            log.warning("PASTE_WARN   | the window has answered too late; nothing pasted");
            return Err(NotSent::TargetLost);
        }
        let result = match mode {
            InsertMode::Clipboard => press_paste_keys(&self.system, *paste_keys, &**log),
            InsertMode::Typing => type_text(&self.system, &delivery.text, stopping, &**log),
        };
        self.system.pause(ARRIVAL_PAUSE);
        result
    }

    fn brought_to_front(&self, target: Option<WindowId>) -> bool {
        let Some(window) = target else { return false };
        target_window::restore(&self.system, window, &self.context.stopping, &*self.context.log);
        self.system.front() == target
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tool_core::stop_switch::StopSwitch;
    use tool_fixtures::replay;
    use windows_sys::Win32::Foundation::ERROR_CANCELLED;

    use super::*;
    use crate::insertion::recorded_windows::{recorded_context, with_all_looks};
    use crate::paste_keys::PasteKeys;
    use crate::recorded_system::{RecordedSystem, call, load, logged, pause, recorded_trace};

    struct Scene {
        system: RecordedSystem,
        stopping: StopSwitch,
        inserter: Inserter<RecordedSystem>,
        delivery: Delivery,
    }

    impl Scene {
        fn new(input: &Value) -> Self {
            let system = RecordedSystem::new(input);
            let is_typing = input["mode"] == "typing";
            let mode = if is_typing { InsertMode::Typing } else { InsertMode::Clipboard };
            let paste_hotkey = input["paste_hotkey"].as_str().unwrap_or("ctrl_v");
            let paste_keys = PasteKeys::from_name(paste_hotkey).unwrap();
            let context = Context { paste_keys, ..recorded_context(&system, mode) };
            let stopping = context.stopping.clone();
            let target = input["target"].as_i64().map(|window| WindowId(window as isize));
            let delivery = Delivery::new(input["text"].as_str().unwrap(), target);
            Self { inserter: Inserter::new(system.clone(), context), system, stopping, delivery }
        }

        fn play(&mut self) -> InsertOutcome {
            self.inserter.insert(&self.delivery)
        }

        fn stop_at_the_first_key(&self) {
            let stopping = self.stopping.clone();
            self.system.trace.observe(move |entry| {
                if entry["call"] == "SendInput" {
                    stopping.stop();
                }
            });
        }
    }

    const CANCELLED: InsertOutcome =
        InsertOutcome::CopiedOnly(NotSent::Rejected { last_error: ERROR_CANCELLED });

    /// The recorded program gave up after the first attempt to open the clipboard.
    const CLIPBOARD_IN_USE: usize = 6;

    #[test]
    fn texts_reach_only_their_window_as_recorded() {
        for case in load("paste_now_require_target").iter().filter(|case| case.index != CLIPBOARD_IN_USE) {
            let mut scene = Scene::new(&case.input);
            let expected = if case.output["result"] == true {
                InsertOutcome::Sent
            } else {
                InsertOutcome::CopiedOnly(NotSent::TargetLost)
            };
            assert_eq!(scene.play(), expected, "{}", case.input["name"]);
            let expected = with_all_looks(recorded_trace(case));
            assert_eq!(scene.system.trace.entries(), expected, "{}", case.input["name"]);
        }
    }

    /// What an older program did differently, or what cannot happen here.
    const CHANGED: &[(usize, &str)] = &[
        (3, "pasted into whatever was in front"),
        (4, "pasted into whatever was in front"),
        (5, "pasted into whatever was in front"),
        (7, "pasted the whole text when typing had failed after a part of it"),
        (10, "gave up when the clipboard was in use for a moment"),
        (11, "called a text sent although every key had been refused"),
        (12, "another operating system"),
        (13, "another operating system"),
    ];

    /// Nobody checked in the older program whether the window had really come to the front.
    fn with_second_look(mut trace: Vec<Value>) -> Vec<Value> {
        if let Some(first_key) = trace.iter().position(|entry| entry["call"] == "SendInput") {
            trace.insert(first_key, call("GetForegroundWindow", &json!([]), &json!(101)));
        }
        trace
    }

    #[test]
    fn texts_are_inserted_as_recorded() {
        replay(env!("CARGO_MANIFEST_DIR"), "paste_now", CHANGED, |case| {
            let mut scene = Scene::new(&case.input);
            let outcome = scene.play();
            assert_eq!(outcome == InsertOutcome::Sent, case.output["result"], "{}", case.input["name"]);
            let expected = with_second_look(recorded_trace(&case));
            assert_eq!(scene.system.trace.entries(), expected, "{}", case.input["name"]);
        });
    }

    fn refused() -> InsertOutcome {
        const ACCESS_DENIED: u32 = 5;
        InsertOutcome::CopiedOnly(NotSent::Rejected { last_error: ACCESS_DENIED })
    }

    #[test]
    fn a_text_is_not_pasted_after_a_part_of_it_has_been_typed() {
        const TYPING_FAILS: usize = 7;
        let mut scene = Scene::new(&load("paste_now")[TYPING_FAILS].input);
        assert_eq!(scene.play(), refused());
        assert_eq!(scene.system.trace.count("SendInput"), 2);
        let message = "PASTE_ERROR  | unicode typing failed: \
                       SendInput failed while typing text; sent=0 last_error=5";
        assert!(scene.system.trace.entries().ends_with(&[logged("ERROR", message), pause(50)]));
    }

    #[test]
    fn refused_keys_are_reported() {
        const ALL_REFUSED: usize = 11;
        let mut scene = Scene::new(&load("paste_now")[ALL_REFUSED].input);
        assert_eq!(scene.play(), refused());
        assert!(scene.system.trace.entries().ends_with(&[pause(50)]));
    }

    #[test]
    fn a_text_that_cannot_be_copied_is_not_sent() {
        let mut scene = Scene::new(&load("paste_now_require_target")[CLIPBOARD_IN_USE].input);
        let InsertOutcome::Failed(reason) = scene.play() else { panic!("the text is not on the clipboard") };
        assert!(reason.starts_with("OpenClipboard failed while setting clipboard text: "), "{reason}");
        let expected = logged("ERROR", &format!("PASTE_ERROR  | paste_now failed: {reason}"));
        assert_eq!(scene.system.trace.entries().last(), Some(&expected));
        assert_eq!(scene.system.trace.count("SendInput"), 0);
    }

    #[test]
    fn a_window_that_comes_late_gets_the_text() {
        let mut scene = Scene::new(&json!({
            "text": "Hi", "target": 101, "foreground": 202, "arrives_at_look": 20,
        }));
        assert_eq!(scene.play(), InsertOutcome::Sent);
    }

    #[test]
    fn nothing_is_pressed_for_a_caller_who_has_given_up() {
        for mode in ["clipboard", "typing"] {
            let mut scene = Scene::new(&json!({"mode": mode, "text": "Hi", "target": 101}));
            scene.delivery.give_up();
            assert_eq!(scene.play(), InsertOutcome::CopiedOnly(NotSent::TargetLost), "{mode}");
            assert_eq!(scene.system.trace.count("SendInput"), 0, "{mode}");
        }
    }

    #[test]
    fn typing_ends_between_two_characters_at_the_stop() {
        let mut scene = Scene::new(&json!({"mode": "typing", "text": "abc", "target": 101}));
        scene.stop_at_the_first_key();
        assert_eq!(scene.play(), CANCELLED);
        assert_eq!(scene.system.trace.count("SendInput"), 1);
    }

    #[test]
    fn paste_keys_are_never_interrupted() {
        let mut scene = Scene::new(&json!({"paste_hotkey": "ctrl_shift_v", "text": "Hi", "target": 101}));
        scene.stop_at_the_first_key();
        assert_eq!(scene.play(), InsertOutcome::Sent);
        assert_eq!(scene.system.trace.count("SendInput"), 6);
    }

    #[test]
    fn a_text_is_only_copied_after_the_stop() {
        for mode in ["clipboard", "typing"] {
            let mut scene = Scene::new(&json!({"mode": mode, "text": "Hi", "target": 101}));
            scene.stopping.stop();
            assert_eq!(scene.play(), CANCELLED, "{mode}");
            assert_eq!(scene.system.trace.count("SetClipboardData"), 1, "{mode}");
            assert_eq!(scene.system.trace.count("SendInput"), 0, "{mode}");
        }
    }
}
