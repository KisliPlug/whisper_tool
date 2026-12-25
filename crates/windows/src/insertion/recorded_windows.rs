//! The windows and desktops of a recorded case.

use std::sync::Arc;

use serde_json::{Value, json};
use tool_core::config::InsertMode;
use tool_core::insertion::WindowId;
use tool_core::stop_switch::StopSwitch;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_RESTORE;

use super::Context;
use super::input_desktop::{DesktopCalls, DesktopId};
use super::system::DESKTOP_ACCESS;
use super::target_window::{MOST_LOOKS, WindowCalls};
use crate::clipboard::{ClipboardWriter, SystemClipboard};
use crate::paste_keys::PasteKeys;
use crate::recorded_system::{Arrival, RecordedSystem, pause};

/// What the insertion works with on this system.
pub(super) fn recorded_context(system: &RecordedSystem, mode: InsertMode) -> Context {
    let writer = ClipboardWriter::new(system.clone());
    Context {
        clipboard: Arc::new(SystemClipboard::with_writer(writer)),
        log: Arc::new(system.trace.clone()),
        mode,
        paste_keys: PasteKeys::from_name("ctrl_v").unwrap(),
        stopping: StopSwitch::new(),
    }
}

/// The recorded program looked only once whether the window had come to the front.
pub(super) fn with_all_looks(mut trace: Vec<Value>) -> Vec<Value> {
    let is_report =
        |entry: &Value| entry["message"].as_str().is_some_and(|text| text.ends_with("match=False"));
    if let Some(report) = trace.iter().position(is_report) {
        let look = trace[report - 1].clone();
        let more = (0..MOST_LOOKS).flat_map(|_| [pause(10), look.clone()]);
        trace.splice(report..report, more);
    }
    trace
}

/// These functions answer with 1 after a success.
fn number(succeeds: bool) -> Value {
    json!(i32::from(succeeds))
}

impl RecordedSystem {
    /// A window that was asked to come to the front can take some looks to arrive.
    fn look_at_front(&self) -> i64 {
        let state = &mut *self.state();
        match &mut state.arrival {
            Some(arrival) if arrival.looks_before > 0 => arrival.looks_before -= 1,
            Some(arrival) => {
                state.front = arrival.window;
                state.arrival = None;
            }
            None => {}
        }
        state.front
    }
}

impl WindowCalls for RecordedSystem {
    fn front(&self) -> Option<WindowId> {
        let front = self.look_at_front();
        self.record("GetForegroundWindow", &json!([]), &json!(front));
        (front != 0).then_some(WindowId(front as isize))
    }

    fn exists(&self, window: WindowId) -> bool {
        let exists = self.is("is_window");
        self.record("IsWindow", &json!([window.0]), &number(exists));
        exists
    }

    /// Not in the recordings.
    fn is_visible(&self, window: WindowId) -> bool {
        self.scene()["invisible"] != window.0
    }

    /// Not in the recordings.
    fn answers(&self, window: WindowId) -> bool {
        self.scene()["hung"] != window.0
    }

    fn is_minimized(&self, window: WindowId) -> bool {
        let is_minimized = self.is("is_iconic");
        self.record("IsIconic", &json!([window.0]), &number(is_minimized));
        is_minimized
    }

    fn show_restored(&self, window: WindowId) {
        if self.is("restore_activates") {
            self.state().front = window.0 as i64;
        }
        self.record("ShowWindow", &json!([window.0, SW_RESTORE]), &number(true));
    }

    fn own_thread(&self) -> u32 {
        self.scene()["my_tid"].as_u64().unwrap() as u32
    }

    fn thread_of(&self, window: WindowId) -> u32 {
        let thread = &self.scene()["thread_of"][window.0.to_string()];
        self.record("GetWindowThreadProcessId", &json!([window.0]), thread);
        thread.as_u64().unwrap() as u32
    }

    fn share_input(&self, own_thread: u32, other_thread: u32) -> bool {
        let succeeds = self.is("attach_ok");
        self.record("AttachThreadInput", &json!([own_thread, other_thread, true]), &number(succeeds));
        succeeds
    }

    fn unshare_input(&self, own_thread: u32, other_thread: u32) {
        self.record("AttachThreadInput", &json!([own_thread, other_thread, false]), &number(true));
    }

    fn bring_to_top(&self, window: WindowId) {
        self.record("BringWindowToTop", &json!([window.0]), &number(true));
    }

    fn set_foreground(&self, window: WindowId) {
        let succeeds = self.is("set_foreground_works");
        if succeeds {
            let looks_before = self.scene()["arrives_at_look"].as_u64().map_or(0, |look| look - 1);
            self.state().arrival = Some(Arrival { window: window.0 as i64, looks_before });
        }
        self.record("SetForegroundWindow", &json!([window.0]), &number(succeeds));
    }

    fn set_focus(&self, window: WindowId) {
        self.record("SetFocus", &json!([window.0]), &json!(window.0));
    }
}

impl DesktopCalls for RecordedSystem {
    fn current_desktop(&self) -> Option<DesktopId> {
        let desktop = self.state().thread_desktop;
        self.record("GetThreadDesktop", &json!([self.own_thread()]), &json!(desktop));
        desktop.map(|desktop| DesktopId(desktop as isize))
    }

    /// Every call opens another handle, also for the same desktop.
    fn open_input_desktop(&self) -> Result<DesktopId, u32> {
        let first = self.scene()["input_desktop"].as_i64();
        let desktop = first.map(|first| first + self.state().opened_desktops);
        self.state().opened_desktops += 1;
        self.record("OpenInputDesktop", &json!([0, false, DESKTOP_ACCESS]), &json!(desktop));
        desktop.map(|desktop| DesktopId(desktop as isize)).ok_or_else(|| self.last_error())
    }

    fn move_thread_to(&self, desktop: DesktopId) -> Result<(), u32> {
        let succeeds = self.is("set_desktop_ok");
        self.record("SetThreadDesktop", &json!([desktop.0]), &json!(succeeds));
        if !succeeds {
            return Err(self.last_error());
        }
        self.state().thread_desktop = Some(desktop.0 as i64);
        Ok(())
    }

    fn close_desktop(&self, desktop: DesktopId) {
        assert_ne!(self.state().thread_desktop, Some(desktop.0 as i64), "the thread still uses it");
        self.record("CloseDesktop", &json!([desktop.0]), &json!(true));
    }

    fn desktop_name(&self, desktop: DesktopId) -> Option<String> {
        self.scene()["desktop_names"][desktop.0.to_string()].as_str().map(str::to_owned)
    }

    fn receives_input(&self, _desktop: DesktopId) -> bool {
        self.is("is_input_desktop_known")
    }
}
