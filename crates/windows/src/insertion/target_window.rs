//! The window that gets the text.

use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::insertion::WindowId;
use tool_core::stop_switch::StopSwitch;

use crate::keyboard::{Keyboard, tap_alt};
use crate::system_calls::Pause;

/// A window that comes to the front does not accept keys at once.
const FOCUS_PAUSE: Duration = Duration::from_millis(50);
/// A busy computer brings the window to the front some time after it has been asked to. Together the looks take
/// a second.
pub(super) const MOST_LOOKS: u32 = 100;
const LOOK_PAUSE: Duration = Duration::from_millis(10);

pub(super) trait WindowCalls {
    /// The window in use. There is none while the focus changes.
    fn front(&self) -> Option<WindowId>;

    fn exists(&self, window: WindowId) -> bool;

    fn is_visible(&self, window: WindowId) -> bool;

    /// Whether the window handles messages. Waits half a second at most. Without an answer every call that needs
    /// the window or its thread can block for as long as the window hangs.
    fn answers(&self, window: WindowId) -> bool;

    fn is_minimized(&self, window: WindowId) -> bool;

    fn show_restored(&self, window: WindowId);

    fn own_thread(&self) -> u32;

    /// 0 if the window is gone.
    fn thread_of(&self, window: WindowId) -> u32;

    /// Lets two threads share the state of the keyboard and the focus. Returns whether they do.
    fn share_input(&self, own_thread: u32, other_thread: u32) -> bool;

    fn unshare_input(&self, own_thread: u32, other_thread: u32);

    fn bring_to_top(&self, window: WindowId);

    fn set_foreground(&self, window: WindowId);

    fn set_focus(&self, window: WindowId);
}

/// The window that the user works in. An invisible one, such as that of a tray icon whose menu was open, can be
/// in front too.
pub(super) fn capture(system: &impl WindowCalls, log: &dyn ActivityLog) -> Option<WindowId> {
    let window = system.front().filter(|window| system.is_visible(*window));
    log.info(&format!("PASTE_TARGET | captured hwnd={}", handle_text(window)));
    window
}

/// Brings the window to the front if it is still there and somewhere else.
///
/// Windows can refuse that, so look afterwards.
pub(super) fn restore(
    system: &(impl WindowCalls + Keyboard + Pause),
    window: WindowId,
    stopping: &StopSwitch,
    log: &dyn ActivityLog,
) {
    if !system.exists(window) {
        return;
    }
    let was_minimized = system.is_minimized(window);
    if was_minimized {
        if !answers(system, window, log) {
            return;
        }
        system.show_restored(window);
    }
    if system.front() == Some(window) {
        if was_minimized {
            system.pause(FOCUS_PAUSE);
        }
        return;
    }
    if !answers(system, window, log) {
        return;
    }
    tap_alt(system);
    activate(system, window);
    let front = front_after_request(system, window, stopping);
    log.info(&format!(
        "PASTE_FOCUS  | target={} foreground_after={} match={}",
        handle_text(Some(window)),
        handle_text(front),
        if front == Some(window) { "True" } else { "False" },
    ));
}

fn answers(system: &impl WindowCalls, window: WindowId, log: &dyn ActivityLog) -> bool {
    let answers = system.answers(window);
    if !answers {
        log.warning(&format!("PASTE_WARN   | the window {} does not answer", handle_text(Some(window))));
    }
    answers
}

/// Returns the window in front, as soon as it is the wanted one and accepts keys.
fn front_after_request(
    system: &(impl WindowCalls + Pause),
    window: WindowId,
    stopping: &StopSwitch,
) -> Option<WindowId> {
    system.pause(FOCUS_PAUSE);
    let mut front = system.front();
    let mut more_looks = 0;
    while front != Some(window) && more_looks < MOST_LOOKS && !stopping.is_stopped() {
        system.pause(LOOK_PAUSE);
        front = system.front();
        more_looks += 1;
    }
    if more_looks > 0 && front == Some(window) {
        system.pause(FOCUS_PAUSE);
    }
    front
}

/// Windows permits a change of the focus to a thread that shares its input with the threads of the old
/// and of the new window.
fn activate(system: &impl WindowCalls, window: WindowId) {
    let own_thread = system.own_thread();
    // Sharing the input with a thread that hangs would block this one too.
    let front = system.front().filter(|front| system.answers(*front));
    let front_thread = front.map_or(0, |front| system.thread_of(front));
    let mut threads = vec![front_thread, system.thread_of(window)];
    threads.dedup();
    let sharing: Vec<u32> = threads
        .into_iter()
        .filter(|thread| *thread != 0 && *thread != own_thread)
        .filter(|thread| system.share_input(own_thread, *thread))
        .collect();
    system.bring_to_top(window);
    system.set_foreground(window);
    system.set_focus(window);
    for thread in sharing {
        system.unshare_input(own_thread, thread);
    }
}

/// `0xC06DA`, or `0x0` when there is no window.
fn handle_text(window: Option<WindowId>) -> String {
    format!("{:#X}", window.map_or(0, |window| window.0))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::insertion::recorded_windows::with_all_looks;
    use crate::recorded_system::{RecordedSystem, call, load, logged, pause, recorded_trace};

    #[test]
    fn the_window_in_use_is_captured_as_recorded() {
        // The other case is an exception, and no call can raise one here.
        for case in load("capture_target_window").iter().filter(|case| case.input.get("raise_in").is_none()) {
            let system = RecordedSystem::new(&case.input);
            let window = capture(&system, &system.trace).map(|window| window.0 as i64);
            assert_eq!(window, case.output["target_hwnd"].as_i64(), "{}", case.input);
            let lines = case.output["log"].as_array().unwrap();
            assert_eq!(&system.trace.entries()[1..], lines.as_slice(), "{}", case.input);
        }
    }

    #[test]
    fn a_window_that_nobody_sees_is_not_captured() {
        let system = RecordedSystem::new(&json!({"foreground": 101, "invisible": 101}));
        assert_eq!(capture(&system, &system.trace), None);
        assert!(system.trace.entries().ends_with(&[logged("INFO", "PASTE_TARGET | captured hwnd=0x0")]));
    }

    /// The recorded program did not give the window time after it had been minimized.
    const COMES_TO_THE_FRONT_BY_ITSELF: usize = 3;

    #[test]
    fn windows_are_brought_back_as_recorded() {
        for case in load("restore_target_window").iter().filter(|case| case.input.get("raise_in").is_none()) {
            let Some(window) = case.input["target"].as_i64() else { continue };
            let system = RecordedSystem::new(&case.input);
            restore(&system, WindowId(window as isize), &StopSwitch::new(), &system.trace);
            let mut expected = with_all_looks(recorded_trace(case));
            if case.index == COMES_TO_THE_FRONT_BY_ITSELF {
                expected.push(pause(50));
            }
            assert_eq!(system.trace.entries(), expected, "{}", case.input["name"]);
        }
    }

    fn restored(scene: &Value) -> RecordedSystem {
        let system = RecordedSystem::new(scene);
        restore(&system, WindowId(101), &StopSwitch::new(), &system.trace);
        system
    }

    #[test]
    fn a_window_that_comes_late_is_waited_for() {
        let system = restored(&json!({"foreground": 202, "arrives_at_look": 3}));
        let look = |front: i64| call("GetForegroundWindow", &json!([]), &json!(front));
        let found = "PASTE_FOCUS  | target=0x65 foreground_after=0x65 match=True";
        assert!(system.trace.entries().ends_with(&[
            pause(50),
            look(202),
            pause(10),
            look(202),
            pause(10),
            look(101),
            pause(50),
            logged("INFO", found),
        ]));
    }

    #[test]
    fn nobody_waits_for_a_window_after_the_stop() {
        let system = RecordedSystem::new(&json!({"foreground": 202, "set_foreground_works": false}));
        let stopping = StopSwitch::new();
        stopping.stop();
        restore(&system, WindowId(101), &stopping, &system.trace);
        let looks_before_and_after_the_request = 3;
        assert_eq!(system.trace.count("GetForegroundWindow"), looks_before_and_after_the_request);
    }

    #[test]
    fn a_window_that_hangs_is_left_alone() {
        for scene in [
            json!({"foreground": 202, "hung": 101}),
            json!({"foreground": 202, "hung": 101, "is_iconic": true}),
        ] {
            let system = restored(&scene);
            let message = "PASTE_WARN   | the window 0x65 does not answer";
            assert!(system.trace.entries().ends_with(&[logged("WARNING", message)]), "{scene}");
            for touching in ["ShowWindow", "AttachThreadInput", "SetForegroundWindow", "SetFocus"] {
                assert_eq!(system.trace.count(touching), 0, "{scene}");
            }
        }
    }

    #[test]
    fn no_input_is_shared_with_a_window_in_front_that_hangs() {
        let system = restored(&json!({"foreground": 202, "hung": 202}));
        let shared: Vec<_> = system
            .trace
            .entries()
            .into_iter()
            .filter(|entry| entry["call"] == "AttachThreadInput")
            .map(|entry| entry["args"].clone())
            .collect();
        assert_eq!(shared, [json!([77, 1001, true]), json!([77, 1001, false])]);
        assert_eq!(system.trace.count("SetForegroundWindow"), 1);
    }
}
