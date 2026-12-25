//! A system for tests. It behaves as the input of a recorded case says, and it writes down what it is asked
//! to do in the form of the recording.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use std::{io, ptr};

use serde_json::{Value, json};
use tool_core::activity_log::{ActivityLog, Severity};
use tool_fixtures::Case;
use windows_sys::Win32::System::Memory::GMEM_MOVEABLE;
use windows_sys::Win32::System::Ole::CLIPBOARD_FORMAT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_INSERT, VK_MENU, VK_SHIFT, VK_V,
};

use crate::clipboard::{ClipboardCalls, GlobalMemory};
use crate::keyboard::{KeyEvent, KeyStroke, Keyboard, Rejection};
use crate::system_calls::Pause;

pub(crate) fn load(name: &str) -> Vec<Case> {
    tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name)
}

/// The calls of a case without their raw bytes, which have a test of their own.
pub(crate) fn recorded_trace(case: &Case) -> Vec<Value> {
    let mut trace = case.output["trace"].as_array().unwrap().clone();
    for entry in &mut trace {
        entry.as_object_mut().unwrap().remove("raw_hex");
    }
    trace
}

pub(crate) fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn call(name: &str, arguments: &Value, answer: &Value) -> Value {
    json!({"call": name, "args": arguments, "ret": answer})
}

pub(crate) fn pause(milliseconds: u64) -> Value {
    json!({"sleep": Duration::from_millis(milliseconds).as_secs_f64()})
}

pub(crate) fn logged(level: &str, message: &str) -> Value {
    json!({"log": level, "message": message})
}

type Observer = Box<dyn Fn(&Value) + Send>;

/// Everything that has happened. Clones write to the same list.
#[derive(Clone, Default)]
pub(crate) struct Trace {
    entries: Arc<Mutex<Vec<Value>>>,
    observer: Arc<Mutex<Option<Observer>>>,
}

impl Trace {
    pub(crate) fn add(&self, entry: Value) {
        if let Some(observer) = &*self.observer.lock().unwrap() {
            observer(&entry);
        }
        self.entries.lock().unwrap().push(entry);
    }

    /// Lets a test look around, or interfere, at the moment of every entry.
    pub(crate) fn observe(&self, observer: impl Fn(&Value) + Send + 'static) {
        *self.observer.lock().unwrap() = Some(Box::new(observer));
    }

    pub(crate) fn entries(&self) -> Vec<Value> {
        self.entries.lock().unwrap().clone()
    }

    pub(crate) fn count(&self, name: &str) -> usize {
        self.entries().iter().filter(|entry| entry["call"] == name).count()
    }
}

impl ActivityLog for Trace {
    fn write(&self, severity: Severity, line: &str) {
        let level = match severity {
            Severity::Info => "INFO",
            Severity::Warning => "WARNING",
            Severity::Error => "ERROR",
            Severity::Critical => "CRITICAL",
        };
        self.add(logged(level, line));
    }
}

/// Clones are the same system.
#[derive(Clone)]
pub(crate) struct RecordedSystem {
    pub(crate) trace: Trace,
    scene: Arc<Value>,
    state: Arc<Mutex<State>>,
}

/// A window on its way to the front.
pub(crate) struct Arrival {
    pub(crate) window: i64,
    /// How often another window is still seen in front.
    pub(crate) looks_before: u64,
}

/// What changes while a case is played.
pub(crate) struct State {
    pub(crate) front: i64,
    pub(crate) arrival: Option<Arrival>,
    pub(crate) thread_desktop: Option<i64>,
    pub(crate) opened_desktops: i64,
    /// How many events the next calls accept. Without a number they accept all.
    send_results: VecDeque<u32>,
    /// How often the clipboard is still in use by another program.
    open_failures: u64,
    /// The bytes that have been put into global memory.
    payload: Option<Vec<u8>>,
}

fn usual_scene() -> Value {
    json!({
        "foreground": 101, "is_window": true, "is_iconic": false, "restore_activates": false,
        "set_foreground_works": true, "attach_ok": true,
        "my_tid": 77, "thread_of": {"101": 1001, "202": 2002},
        "thread_desktop": 800, "input_desktop": 900, "set_desktop_ok": true,
        "desktop_names": {"800": "Default", "900": "Default"}, "is_input_desktop_known": false,
        "handle": 20480, "alloc_ok": true, "lock_ok": true, "open_clipboard_ok": true, "open_failures": 0,
        "empty_clipboard_ok": true, "set_clipboard_ok": true,
        "send_results": [], "last_error": 0,
    })
}

impl RecordedSystem {
    /// `changes` is the input of a case. What it does not mention is as usual.
    pub(crate) fn new(changes: &Value) -> Self {
        let mut scene = usual_scene();
        for (key, value) in changes.as_object().unwrap() {
            scene[key] = value.clone();
        }
        let send_results = scene["send_results"].as_array().unwrap().iter();
        let state = State {
            front: scene["foreground"].as_i64().unwrap(),
            arrival: None,
            thread_desktop: scene["thread_desktop"].as_i64(),
            opened_desktops: 0,
            send_results: send_results.map(|accepted| accepted.as_u64().unwrap() as u32).collect(),
            open_failures: scene["open_failures"].as_u64().unwrap(),
            payload: None,
        };
        Self { trace: Trace::default(), scene: Arc::new(scene), state: Arc::new(Mutex::new(state)) }
    }

    pub(crate) fn scene(&self) -> &Value {
        &self.scene
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn is(&self, key: &str) -> bool {
        self.scene[key].as_bool().unwrap()
    }

    pub(crate) fn last_error(&self) -> u32 {
        self.scene["last_error"].as_u64().unwrap() as u32
    }

    pub(crate) fn record(&self, name: &str, arguments: &Value, answer: &Value) {
        self.trace.add(call(name, arguments, answer));
    }

    /// The bytes that were written last, in the form of the recording.
    pub(crate) fn payload(&self) -> Option<String> {
        self.state().payload.as_deref().map(hexadecimal)
    }

    /// A step in changing the clipboard. The recordings name the one that fails in one of two ways.
    fn clipboard_step(&self, name: &str, switch: &str) -> io::Result<()> {
        if self.is(switch) && self.scene["fail_in"] != name {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(self.last_error() as i32))
        }
    }
}

impl Pause for RecordedSystem {
    fn pause(&self, time: Duration) {
        self.trace.add(json!({"sleep": time.as_secs_f64()}));
    }
}

impl Keyboard for RecordedSystem {
    /// The usual keyboard.
    fn scan_code(&self, key: u16) -> u16 {
        match key {
            VK_SHIFT => 0x2A,
            VK_CONTROL => 0x1D,
            VK_MENU => 0x38,
            VK_INSERT => 0x52,
            VK_V => 0x2F,
            _ => panic!("nobody should press the key {key:#x}"),
        }
    }

    fn send(&self, events: &[KeyEvent]) -> Result<(), Rejection> {
        let accepted = self.state().send_results.pop_front().unwrap_or(events.len() as u32);
        let sent =
            |event: &KeyEvent| json!({"wVk": event.key, "wScan": event.scan_code, "dwFlags": event.flags});
        let sent: Value = events.iter().map(sent).collect();
        let size = size_of::<INPUT>();
        self.trace.add(json!({"call": "SendInput", "events": sent, "cbSize": size, "ret": accepted}));
        if accepted as usize == events.len() {
            Ok(())
        } else {
            Err(Rejection { accepted, last_error: self.last_error() })
        }
    }

    fn send_unchecked(&self, stroke: KeyStroke) {
        self.trace.add(unchecked(stroke));
    }
}

/// The older way to send a key, as it is recorded.
pub(crate) fn unchecked(stroke: KeyStroke) -> Value {
    let flags = if stroke.is_up { KEYEVENTF_KEYUP } else { 0 };
    call("keybd_event", &json!([stroke.key, 0, flags, 0]), &Value::Null)
}

impl ClipboardCalls for RecordedSystem {
    fn allocate(&self, size: usize) -> io::Result<GlobalMemory> {
        let result = self.clipboard_step("GlobalAlloc", "alloc_ok");
        let handle = if result.is_ok() { self.scene["handle"].clone() } else { Value::Null };
        self.record("GlobalAlloc", &json!([GMEM_MOVEABLE, size]), &handle);
        let address = handle.as_u64().unwrap_or_default() as usize;
        result.map(|()| GlobalMemory { handle: ptr::without_provenance_mut(address), size })
    }

    fn fill(&self, memory: &GlobalMemory, content: &[u8]) -> io::Result<()> {
        let handle = json!([memory.handle.addr()]);
        let result = self.clipboard_step("GlobalLock", "lock_ok");
        let address = if result.is_ok() { json!("ptr") } else { Value::Null };
        self.record("GlobalLock", &handle, &address);
        result?;
        assert_eq!(content.len(), memory.size);
        self.state().payload = Some(content.to_vec());
        self.record("GlobalUnlock", &handle, &Value::Null);
        Ok(())
    }

    fn free(&self, memory: GlobalMemory) {
        self.record("GlobalFree", &json!([memory.handle.addr()]), &Value::Null);
    }

    fn open(&self) -> io::Result<()> {
        let mut result = self.clipboard_step("OpenClipboard", "open_clipboard_ok");
        {
            let mut state = self.state();
            if state.open_failures > 0 {
                state.open_failures -= 1;
                result = Err(io::Error::from_raw_os_error(self.last_error() as i32));
            }
        }
        self.record("OpenClipboard", &json!([null]), &json!(result.is_ok()));
        result
    }

    fn empty(&self) -> io::Result<()> {
        let result = self.clipboard_step("EmptyClipboard", "empty_clipboard_ok");
        self.record("EmptyClipboard", &json!([]), &json!(result.is_ok()));
        result
    }

    fn hand_over(&self, format: CLIPBOARD_FORMAT, memory: &GlobalMemory) -> io::Result<()> {
        let handle = memory.handle.addr();
        let result = self.clipboard_step("SetClipboardData", "set_clipboard_ok");
        let answer = if result.is_ok() { json!(handle) } else { Value::Null };
        self.record("SetClipboardData", &json!([format, handle]), &answer);
        result
    }

    fn close(&self) {
        self.record("CloseClipboard", &json!([]), &json!(true));
    }
}
