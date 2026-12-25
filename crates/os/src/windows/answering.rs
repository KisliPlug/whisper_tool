//! Answers of windows whose thread waits for something else.

use std::os::windows::io::AsRawHandle;
use std::ptr;
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW,
    QS_SENDMESSAGE,
};

/// Windows takes a thread for hung that has not looked at its messages for five seconds.
const LOOK_INTERVAL_MS: u32 = 1000;

/// Returns early when Windows refuses to wait like this.
pub(crate) fn answer_until_end_of<T>(thread: &JoinHandle<T>) {
    let handle = thread.as_raw_handle();
    loop {
        // SAFETY: there is one handle, and it is open as long as `thread` exists.
        let reason = unsafe {
            MsgWaitForMultipleObjectsEx(1, &handle, LOOK_INTERVAL_MS, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE)
        };
        if reason == WAIT_OBJECT_0 || reason == WAIT_FAILED {
            return;
        }
        answer_sent_messages();
    }
}

/// Windows calls the handlers of sent messages from here. Posted messages stay in their queue.
fn answer_sent_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is valid for writing. Null asks for all windows of this thread.
    unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) };
}

#[cfg(test)]
mod tests {
    use std::thread;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_MESSAGE, PM_REMOVE, PostMessageW, SMTO_NORMAL, SendMessageTimeoutW, WM_APP,
    };

    use super::*;
    use crate::join_while_answering;
    use crate::windows::{Window, WindowHandler, WindowSpec};

    const QUESTION: u32 = WM_APP;
    const INPUT: u32 = WM_APP + 1;

    struct Answering;

    impl WindowHandler for Answering {
        fn handle(&mut self, _: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> Option<LRESULT> {
            (message == QUESTION).then_some(wparam as LRESULT + 1)
        }
    }

    /// `None` when no answer comes for ten seconds.
    fn ask(window: usize, question: usize) -> Option<usize> {
        const PATIENCE_MS: u32 = 10_000;
        let mut answer = 0;
        // SAFETY: the message carries no pointers, and Windows writes one number.
        let is_answered = unsafe {
            SendMessageTimeoutW(window as HWND, QUESTION, question, 0, SMTO_NORMAL, PATIENCE_MS, &mut answer)
        };
        (is_answered != 0).then_some(answer)
    }

    #[test]
    fn a_waiting_window_answers_and_keeps_its_input() {
        let spec =
            WindowSpec { class_name: "ToolOsAnsweringTest", owner: HWND_MESSAGE, ..WindowSpec::default() };
        let window = Window::create(&spec, Answering).unwrap();
        // SAFETY: the window belongs to this thread and the message carries no pointers.
        assert_ne!(unsafe { PostMessageW(window.handle(), INPUT, 0, 0) }, 0);

        let handle = window.handle() as usize;
        let asking = thread::spawn(move || [ask(handle, 1), ask(handle, 41)]);
        assert_eq!(join_while_answering(asking).unwrap(), [Some(2), Some(42)]);

        let mut message = MSG::default();
        // SAFETY: `message` is valid for writing.
        assert_ne!(unsafe { PeekMessageW(&mut message, window.handle(), 0, 0, PM_REMOVE) }, 0);
        assert_eq!(message.message, INPUT);
    }

    #[test]
    fn a_panic_of_the_thread_is_told() {
        let thread = thread::spawn(|| panic!("this panic belongs to the test"));
        assert!(join_while_answering(thread).is_err());
    }
}
