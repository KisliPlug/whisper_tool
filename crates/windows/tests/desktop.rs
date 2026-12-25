//! Checks that need a keyboard, a clipboard and a person in front of the screen. They press keys, make
//! sounds and replace the content of the clipboard. Run them one at a time and keep your hands off:
//! `cargo test -p tool-windows --test all desktop:: -- --ignored --test-threads 1 --nocapture`
#![cfg(windows)]

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{self, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use std::{fs, ptr, slice, thread};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clipboard::Clipboard;
use tool_core::config::InsertMode;
use tool_core::cue::{Cue, CuePlayer};
use tool_core::hotkey_event::{Edge, HotkeyEvent, Mode};
use tool_core::insertion::{InsertOptions, InsertOutcome, WindowId};
use tool_core::process_target::ProcessTarget;
use tool_os::windows::{run_message_loop, text_until_zero, wide};
use tool_windows::hotkey::{HotkeySet, start_poller};
use tool_windows::{CueThread, SystemClipboard, focus_guard, process_killer, text_output};
use windows_sys::Win32::Foundation::{HANDLE, HWND};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT, CLIPBOARD_FORMAT};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_F24, keybd_event,
};
use windows_sys::Win32::UI::Shell::DragQueryFileW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextW, SPI_GETFOREGROUNDLOCKTIMEOUT, SPI_SETFOREGROUNDLOCKTIMEOUT,
    SPIF_SENDCHANGE, SetWindowTextW, SystemParametersInfoW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const PATIENCE: Duration = Duration::from_secs(10);

struct PrintedLog;

impl ActivityLog for PrintedLog {
    fn write(&self, severity: Severity, line: &str) {
        println!("{severity:?} {line}");
    }
}

fn read_clipboard<T>(format: CLIPBOARD_FORMAT, read: impl FnOnce(HANDLE) -> T) -> T {
    // SAFETY: the handle belongs to the clipboard and is used only while that is open.
    unsafe {
        assert_ne!(OpenClipboard(ptr::null_mut()), 0);
        let content = GetClipboardData(format.into());
        assert!(!content.is_null(), "there is nothing in the format {format}");
        let result = read(content);
        CloseClipboard();
        result
    }
}

#[test]
#[ignore = "needs a desktop"]
fn copied_text_can_be_read_back() {
    let copied = "Привет, world 🙂\r\n second line";
    SystemClipboard::new().set_text(copied).unwrap();
    let found = read_clipboard(CF_UNICODETEXT, |memory| {
        // SAFETY: the memory has this size and stays where it is until it is unlocked.
        unsafe {
            let units = slice::from_raw_parts(GlobalLock(memory).cast::<u16>(), GlobalSize(memory) / 2);
            let found = text_until_zero(units);
            GlobalUnlock(memory);
            found
        }
    });
    assert_eq!(found, copied);
}

/// Afterwards `Paste` in the Explorer creates a copy of the program that ran this test.
#[test]
#[ignore = "needs a desktop"]
fn copied_files_can_be_read_back() {
    let program = std::env::current_exe().unwrap();
    SystemClipboard::new().set_files(slice::from_ref(&program)).unwrap();
    let found = read_clipboard(CF_HDROP, |files| {
        let mut name = [0_u16; 1024];
        // SAFETY: the pointer and the size describe `name`.
        let length = unsafe { DragQueryFileW(files, 0, name.as_mut_ptr(), name.len() as u32) };
        text_until_zero(&name[..length as usize])
    });
    assert_eq!(found, program.to_str().unwrap());
}

fn lock_timeout() -> u32 {
    let mut timeout = 0_u32;
    // SAFETY: the call writes one number of this size to the address.
    let is_known = unsafe {
        SystemParametersInfoW(SPI_GETFOREGROUNDLOCKTIMEOUT, 0, ptr::from_mut(&mut timeout).cast(), 0)
    };
    assert_ne!(is_known, 0);
    timeout
}

fn set_lock_timeout(timeout: u32) {
    // Windows lets only the program with the last input write.
    send_f24(0);
    send_f24(KEYEVENTF_KEYUP);
    // SAFETY: the call takes the number itself in place of an address.
    unsafe {
        let value = ptr::without_provenance_mut(timeout as usize);
        SystemParametersInfoW(SPI_SETFOREGROUNDLOCKTIMEOUT, 0, value, SPIF_SENDCHANGE);
    }
}

/// Puts the setting back, also after a check that fails.
struct FoundTimeout(u32);

impl Drop for FoundTimeout {
    fn drop(&mut self) {
        set_lock_timeout(self.0);
        println!("the timeout was {}, now it is {}", self.0, lock_timeout());
    }
}

#[test]
#[ignore = "needs a desktop"]
fn the_focus_lock_puts_the_former_value_back() {
    const PROTECTED: u32 = 600_000;
    let _found = FoundTimeout(lock_timeout());
    let before = 200_000;
    set_lock_timeout(before);
    assert_eq!(lock_timeout(), before, "Windows does not accept the change");
    let guard = focus_guard(Arc::new(PrintedLog));
    for _ in 0..2 {
        println!("{}", guard.toggle().log_line);
        assert_eq!(lock_timeout(), PROTECTED);
        println!("{}", guard.toggle().log_line);
        assert_eq!(lock_timeout(), before);
    }
    guard.enable();
    println!("{}", guard.restore().unwrap().log_line);
    assert_eq!(lock_timeout(), before);
}

/// Listen: one tone each for the voice keys, two for an error, two up and two down for a video, a click.
#[test]
#[ignore = "needs a desktop"]
fn every_cue_can_be_heard() {
    let player = CueThread::start().unwrap();
    let cues =
        [Cue::VoiceStart, Cue::VoiceStop, Cue::VoiceError, Cue::VideoStart, Cue::VideoStop, Cue::Shutter];
    for cue in cues {
        println!("{cue:?}");
        player.play(cue);
        thread::sleep(Duration::from_secs(1));
    }
}

fn send_f24(flags: KEYBD_EVENT_FLAGS) {
    // SAFETY: the call has no preconditions.
    unsafe { keybd_event(VK_F24 as u8, 0, flags, 0) }
}

#[test]
#[ignore = "needs a desktop"]
fn a_key_is_seen_while_it_is_down() {
    let mut keys = HotkeySet::default();
    let binding = keys.bind("f24", Mode::Hold).unwrap();
    let (sender, events) = mpsc::channel();
    let poller = start_poller(keys, move |event| sender.send(event).unwrap()).unwrap();
    for (flags, edge) in [(0, Edge::Press), (KEYEVENTF_KEYUP, Edge::Release)] {
        send_f24(flags);
        assert_eq!(events.recv_timeout(PATIENCE).unwrap(), HotkeyEvent { binding, edge });
    }
    poller.stop();
}

/// Opens a window that is nothing but a text field. It stays until the test program ends.
fn open_text_window() -> WindowId {
    let (sender, opened) = mpsc::channel();
    thread::spawn(move || {
        let (class_name, content) = (wide("EDIT"), wide(""));
        let (x, y, width, height) = (100, 100, 600, 200);
        let none = ptr::null_mut();
        // SAFETY: both texts end with a zero, and the class belongs to the system.
        let window = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                content.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                x,
                y,
                width,
                height,
                none,
                none,
                none,
                ptr::null(),
            )
        };
        sender.send(window as isize).expect("somebody waits for the window");
        run_message_loop().expect("messages arrive");
    });
    WindowId(opened.recv_timeout(PATIENCE).expect("the window opens"))
}

fn content(window: HWND) -> String {
    let mut content = [0_u16; 1024];
    // SAFETY: the pointer and the size describe `content`.
    unsafe { GetWindowTextW(window, content.as_mut_ptr(), content.len() as i32) };
    text_until_zero(&content)
}

#[test]
#[ignore = "needs a desktop"]
fn a_text_arrives_in_its_window() {
    let window = open_text_window();
    let handle: HWND = ptr::without_provenance_mut(window.0 as usize);
    let expected = "Привет, world 🙂";
    for (mode, paste_hotkey) in [
        (InsertMode::Clipboard, "ctrl_v"),
        (InsertMode::Clipboard, "shift_insert"),
        (InsertMode::Typing, "ctrl_v"),
    ] {
        println!("{mode:?} {paste_hotkey}");
        let options = InsertOptions { mode, paste_hotkey: paste_hotkey.to_owned() };
        let output = text_output(options, Arc::new(SystemClipboard::new()), Arc::new(PrintedLog)).unwrap();
        assert_eq!(output.insert(expected, Some(window)), InsertOutcome::Sent);
        assert_eq!(output.capture_target(), Some(window));
        let deadline = Instant::now() + PATIENCE;
        while content(handle) != expected {
            assert!(Instant::now() < deadline, "the window contains {:?}", content(handle));
            thread::sleep(Duration::from_millis(20));
        }
        // SAFETY: the text ends with a zero.
        unsafe { SetWindowTextW(handle, wide("").as_ptr()) };
    }
}

/// Ends a copy of the command line program with a name of its own, and what that has started.
#[test]
#[ignore = "needs a desktop"]
fn a_program_ends_with_everything_it_has_started() {
    let folder = tempfile::tempdir().unwrap();
    let name = format!("tool-victim-{}", process::id());
    let program = folder.path().join(format!("{name}.exe"));
    fs::copy(std::env::var_os("ComSpec").unwrap(), &program).unwrap();
    // The first process ends at once, so the copy does not count as started by this program.
    let mut starter = Command::new("cmd")
        .args(["/c", "start", "no title", "/b"])
        .arg(&program)
        .args(["/c", "ping -n 60 127.0.0.1"])
        .stdout(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    let mut output = starter.stdout.take().unwrap();
    starter.wait().unwrap();
    // The first answers show that everything is running.
    output.read_exact(&mut [0; 40]).unwrap();

    let installation = std::env::current_exe().unwrap().parent().unwrap().to_owned();
    let started = Instant::now();
    let names = process_killer(installation).kill_matching(&ProcessTarget::new(&name).unwrap()).unwrap();
    assert_eq!(names, [name]);
    // The output ends when nobody can write to it any more.
    output.read_to_end(&mut Vec::new()).unwrap();
    assert!(started.elapsed() < Duration::from_secs(30), "it ended by itself");
}
