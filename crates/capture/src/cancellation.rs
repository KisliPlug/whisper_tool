//! Ends a selection from another thread.

use std::sync::{Mutex, MutexGuard};

use tool_core::mutex::lock;
use tool_core::screen::ScreenError;
use tool_os::windows::Window;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

/// Shared by the thread that shows a picker and the threads that may close it.
#[derive(Default)]
pub(crate) struct Cancellation {
    stage: Mutex<Stage>,
}

#[derive(Clone, Copy, Default)]
enum Stage {
    #[default]
    Idle,
    /// The selection has begun, but its window does not exist yet or no longer.
    WithoutWindow { cancelled: bool },
    /// The handle is kept as a number, because pointers are not shared between threads.
    WithWindow { handle: isize },
}

impl Cancellation {
    /// Only one selection can run at a time. It lasts until the returned value is dropped.
    pub(crate) fn begin(&self) -> Result<RunningSelection<'_>, ScreenError> {
        let mut stage = self.stage();
        if !matches!(*stage, Stage::Idle) {
            return Err(ScreenError::new("another selection is still open"));
        }
        *stage = Stage::WithoutWindow { cancelled: false };
        Ok(RunningSelection { cancellation: self })
    }

    /// Ends the selection that is running. Without one it does nothing.
    pub(crate) fn cancel(&self) {
        let mut stage = self.stage();
        match &mut *stage {
            Stage::Idle => {}
            Stage::WithoutWindow { cancelled } => *cancelled = true,
            Stage::WithWindow { handle } => {
                // SAFETY: the message carries no pointers. The window exists, because it waits for the
                // lock before it is destroyed. The call can fail only when 10,000 messages wait for it.
                unsafe { PostMessageW(*handle as HWND, WM_CLOSE, 0, 0) };
            }
        }
    }

    fn stage(&self) -> MutexGuard<'_, Stage> {
        // Every change is a single assignment, so that a panic cannot leave a half finished one.
        lock(&self.stage)
    }
}

pub(crate) struct RunningSelection<'a> {
    cancellation: &'a Cancellation,
}

impl RunningSelection<'_> {
    /// Lets [`Cancellation::cancel`] close this window from now on. `None` when it was called before.
    pub(crate) fn connect<'a>(&'a self, window: &'a Window) -> Option<ConnectedWindow<'a>> {
        let mut stage = self.cancellation.stage();
        if matches!(*stage, Stage::WithoutWindow { cancelled: true }) {
            return None;
        }
        *stage = Stage::WithWindow { handle: window.handle() as isize };
        Some(ConnectedWindow { cancellation: self.cancellation, _window: window })
    }
}

impl Drop for RunningSelection<'_> {
    fn drop(&mut self) {
        *self.cancellation.stage() = Stage::Idle;
    }
}

/// Borrows the window, so that it cannot be destroyed while other threads know its handle.
pub(crate) struct ConnectedWindow<'a> {
    cancellation: &'a Cancellation,
    _window: &'a Window,
}

impl Drop for ConnectedWindow<'_> {
    fn drop(&mut self) {
        *self.cancellation.stage() = Stage::WithoutWindow { cancelled: false };
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::thread;

    use tool_os::windows::{WindowHandler, WindowSpec, run_message_loop};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_MESSAGE, PostQuitMessage};

    use super::*;

    struct CountsRequests(Rc<Cell<u32>>);

    impl WindowHandler for CountsRequests {
        fn handle(&mut self, _: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
            (message == WM_CLOSE).then(|| {
                self.0.set(self.0.get() + 1);
                // SAFETY: the call has no conditions.
                unsafe { PostQuitMessage(0) };
                0
            })
        }
    }

    /// Message-only windows are never visible.
    fn invisible_window() -> (Window, Rc<Cell<u32>>) {
        let requests = Rc::new(Cell::new(0));
        let spec =
            WindowSpec { class_name: "CancellationTest", owner: HWND_MESSAGE, ..WindowSpec::default() };
        (Window::create(&spec, CountsRequests(requests.clone())).unwrap(), requests)
    }

    #[test]
    fn another_thread_closes_the_window() {
        let cancellation = Cancellation::default();
        let selection = cancellation.begin().unwrap();
        let (window, requests) = invisible_window();
        let connected = selection.connect(&window);
        assert!(connected.is_some());
        thread::scope(|scope| {
            scope.spawn(|| cancellation.cancel());
        });
        run_message_loop().unwrap();
        assert_eq!(requests.get(), 1);
    }

    #[test]
    fn request_before_the_window_is_not_lost() {
        let cancellation = Cancellation::default();
        let selection = cancellation.begin().unwrap();
        cancellation.cancel();
        let (window, _) = invisible_window();
        assert!(selection.connect(&window).is_none());
    }

    #[test]
    fn request_without_a_selection_does_not_reach_the_next_one() {
        let cancellation = Cancellation::default();
        cancellation.cancel();
        let selection = cancellation.begin().unwrap();
        let (window, _) = invisible_window();
        assert!(selection.connect(&window).is_some());
    }

    #[test]
    fn selections_do_not_overlap() {
        let cancellation = Cancellation::default();
        let first = cancellation.begin().unwrap();
        assert!(cancellation.begin().is_err());
        cancellation.cancel();
        drop(first);
        let second = cancellation.begin().unwrap();
        let (window, _) = invisible_window();
        assert!(second.connect(&window).is_some());
    }
}
