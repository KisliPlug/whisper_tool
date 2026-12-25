//! The thread that looks at the keyboard.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tool_core::hotkey_event::HotkeyEvent;
use tool_core::stop_switch::StopSwitch;

use super::set::HotkeySet;
use crate::keyboard;

/// Shorter presses can be missed.
const INTERVAL: Duration = Duration::from_millis(10);

/// Watches the hotkeys until it is stopped or dropped.
pub struct HotkeyPoller {
    stopping: StopSwitch,
    thread: Option<JoinHandle<()>>,
}

/// Reports every event, one after another, on the thread of the poller.
///
/// `on_event` has to return at once, because nobody looks at the keyboard meanwhile. It must not stop the
/// poller, which would wait for itself.
pub fn start_poller(
    keys: HotkeySet,
    on_event: impl FnMut(HotkeyEvent) + Send + 'static,
) -> io::Result<HotkeyPoller> {
    HotkeyPoller::start(keys, keyboard::is_down, on_event)
}

impl HotkeyPoller {
    fn start(
        mut keys: HotkeySet,
        is_down: impl Fn(u16) -> bool + Send + 'static,
        mut on_event: impl FnMut(HotkeyEvent) + Send + 'static,
    ) -> io::Result<Self> {
        let stopping = StopSwitch::new();
        let asked_to_stop = stopping.clone();
        let watch = move || {
            while !asked_to_stop.is_stopped() {
                for event in keys.poll(&is_down) {
                    // The panic hook has reported it. One failed action must not switch off all keys.
                    let _ = catch_unwind(AssertUnwindSafe(|| on_event(event)));
                }
                thread::sleep(INTERVAL);
            }
        };
        let thread = thread::Builder::new().name("hotkeys".to_owned()).spawn(watch)?;
        Ok(Self { stopping, thread: Some(thread) })
    }

    /// No event arrives after it has returned, not even the release of a key that is still down.
    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for HotkeyPoller {
    fn drop(&mut self) {
        self.stopping.stop();
        if let Some(thread) = self.thread.take() {
            // It cannot end with a panic: the receiver is guarded, and nothing else in the loop can fail.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU16, Ordering};
    use std::sync::{Arc, mpsc};

    use tool_core::hotkey_event::{Edge, Mode};

    use super::*;

    const NO_KEY: u16 = 0;
    const F20: u16 = 0x83;
    const F21: u16 = 0x84;
    /// Only ends a test that would hang otherwise.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// A keyboard on which at most one key is down.
    fn fake_keyboard() -> (Arc<AtomicU16>, impl Fn(u16) -> bool + Send + 'static) {
        let pressed = Arc::new(AtomicU16::new(NO_KEY));
        let shared = Arc::clone(&pressed);
        (pressed, move |key| shared.load(Ordering::SeqCst) == key)
    }

    #[test]
    fn events_arrive_in_order_and_end_with_stop() {
        let mut keys = HotkeySet::default();
        let voice = keys.bind("f21", Mode::Hold).unwrap();
        let (pressed, is_down) = fake_keyboard();
        let (sender, events) = mpsc::channel();
        let poller = HotkeyPoller::start(keys, is_down, move |event| sender.send(event).unwrap()).unwrap();
        for (key, edge) in [(F21, Edge::Press), (NO_KEY, Edge::Release), (F21, Edge::Press)] {
            pressed.store(key, Ordering::SeqCst);
            assert_eq!(events.recv_timeout(PATIENCE).unwrap(), HotkeyEvent { binding: voice, edge });
        }
        poller.stop();
        pressed.store(NO_KEY, Ordering::SeqCst);
        // The sender is gone together with the thread, so nothing can follow.
        assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn keys_still_work_after_an_action_has_failed() {
        let mut keys = HotkeySet::default();
        let failing = keys.bind("f20", Mode::Toggle).unwrap();
        let working = keys.bind("f21", Mode::Toggle).unwrap();
        let (pressed, is_down) = fake_keyboard();
        let (sender, events) = mpsc::channel();
        let on_event = move |event: HotkeyEvent| {
            sender.send(event.binding).unwrap();
            assert_ne!(event.binding, failing, "this action fails on purpose");
        };
        let _poller = HotkeyPoller::start(keys, is_down, on_event).unwrap();
        for (key, binding) in [(F20, failing), (F21, working)] {
            pressed.store(key, Ordering::SeqCst);
            assert_eq!(events.recv_timeout(PATIENCE).unwrap(), binding);
        }
    }
}
