//! A window and the object that receives its messages.

use std::cell::RefCell;
use std::io;
use std::marker::PhantomData;
use std::panic::{self, AssertUnwindSafe};
use std::ptr;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
    GetMessageW, GetWindowLongPtrW, IDC_ARROW, IsWindow, LoadCursorW, MSG, RegisterClassExW,
    SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_NCCREATE, WM_NCDESTROY,
    WNDCLASSEXW,
};
use windows_sys::core::PCWSTR;

use super::wide;

pub trait WindowHandler {
    /// `None` leaves the message to Windows.
    ///
    /// A message that arrives while another one is being handled, for example because the handler
    /// moves its own window, goes to Windows directly.
    fn handle(&mut self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT>;
}

type SharedHandler = RefCell<Box<dyn WindowHandler>>;

pub struct WindowSpec<'a> {
    /// Unique within the program. Windows of one class share the cursor.
    pub class_name: &'a str,
    pub title: &'a str,
    pub style: WINDOW_STYLE,
    pub extended_style: WINDOW_EX_STYLE,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub owner: HWND,
    /// One of the `IDC_` constants.
    pub cursor: PCWSTR,
}

impl Default for WindowSpec<'_> {
    fn default() -> Self {
        Self {
            class_name: "",
            title: "",
            style: 0,
            extended_style: 0,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            owner: ptr::null_mut(),
            cursor: IDC_ARROW,
        }
    }
}

/// Belongs to the thread that created it. Dropping it closes the window.
pub struct Window {
    handle: HWND,
    not_send: PhantomData<Rc<()>>,
}

impl Window {
    /// Creates the window without showing it. The handler already receives the messages of the creation.
    pub fn create(spec: &WindowSpec<'_>, handler: impl WindowHandler + 'static) -> io::Result<Self> {
        let instance = register_class(spec)?;
        let class_name = wide(spec.class_name);
        let title = wide(spec.title);
        let handler: Rc<SharedHandler> = Rc::new(RefCell::new(Box::new(handler)));
        // SAFETY: the texts end with zero and the handler lives until the call returns. `attach`
        // takes a share of its own for the lifetime of the window.
        let handle = unsafe {
            CreateWindowExW(
                spec.extended_style,
                class_name.as_ptr(),
                title.as_ptr(),
                spec.style,
                spec.x,
                spec.y,
                spec.width,
                spec.height,
                spec.owner,
                ptr::null_mut(),
                instance,
                Rc::as_ptr(&handler).cast(),
            )
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, not_send: PhantomData })
    }

    pub fn handle(&self) -> HWND {
        self.handle
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: both calls accept handles of windows that no longer exist. The window belongs to
        // this thread, because `Window` cannot be sent to another one.
        unsafe {
            if IsWindow(self.handle) != 0 {
                DestroyWindow(self.handle);
            }
        }
    }
}

fn register_class(spec: &WindowSpec<'_>) -> io::Result<HINSTANCE> {
    let class_name = wide(spec.class_name);
    // SAFETY: null asks for the program itself.
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(dispatch),
        hInstance: instance,
        // SAFETY: `cursor` is one of the constants of the system.
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), spec.cursor) },
        lpszClassName: class_name.as_ptr(),
        ..WNDCLASSEXW::default()
    };
    // SAFETY: the structure is complete and its texts live until the call returns.
    if unsafe { RegisterClassExW(&class) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
            return Err(error);
        }
    }
    Ok(instance)
}

/// Windows calls this function for every message.
unsafe extern "system" fn dispatch(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: with this message `lparam` points to the parameters of `Window::create`.
        unsafe { attach(window, &*(lparam as *const CREATESTRUCTW)) };
    }
    // SAFETY: only `attach` and `detach` write the slot that is read here.
    let handler = unsafe { attached(window) };
    if message == WM_NCDESTROY {
        // SAFETY: this is the last message of the window, and it arrives once.
        unsafe { detach(window) };
    }
    let result = handler.and_then(|handler| {
        let mut handler = handler.try_borrow_mut().ok()?;
        let call = AssertUnwindSafe(|| handler.handle(window, message, wparam, lparam));
        // The panic hook has reported the panic. It must not travel through Windows.
        panic::catch_unwind(call).unwrap_or_default()
    });
    // SAFETY: the arguments are passed on unchanged.
    result.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

/// Gives the window its own share of the handler.
unsafe fn attach(window: HWND, creation: &CREATESTRUCTW) {
    let handler = creation.lpCreateParams.cast::<SharedHandler>();
    // SAFETY: the pointer comes from the `Rc` that `Window::create` holds during this message.
    unsafe {
        Rc::increment_strong_count(handler);
        SetWindowLongPtrW(window, GWLP_USERDATA, handler as isize);
    }
}

/// A share for the duration of one message: the handler may destroy its own window.
unsafe fn attached(window: HWND) -> Option<Rc<SharedHandler>> {
    // SAFETY: the slot is empty or holds the share taken by `attach`.
    unsafe {
        let handler = GetWindowLongPtrW(window, GWLP_USERDATA) as *const SharedHandler;
        (!handler.is_null()).then(|| {
            Rc::increment_strong_count(handler);
            Rc::from_raw(handler)
        })
    }
}

unsafe fn detach(window: HWND) {
    // SAFETY: the slot is empty or holds the share taken by `attach`, which is returned here.
    unsafe {
        let handler = SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *const SharedHandler;
        if !handler.is_null() {
            drop(Rc::from_raw(handler));
        }
    }
}

/// Delivers messages to the windows of this thread until one of them calls `PostQuitMessage`.
pub fn run_message_loop() -> io::Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is valid for writing, and is read only after it has been filled.
        unsafe {
            match GetMessageW(&mut message, ptr::null_mut(), 0, 0) {
                0 => return Ok(()),
                -1 => return Err(io::Error::last_os_error()),
                _ => {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_MESSAGE, SendMessageW, WM_APP};

    use super::*;

    const ANSWER: u32 = WM_APP;
    const CLOSE_ITSELF: u32 = WM_APP + 1;
    const PANIC: u32 = WM_APP + 2;

    struct Probe {
        dropped: Rc<Cell<bool>>,
    }

    impl WindowHandler for Probe {
        fn handle(&mut self, window: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> Option<LRESULT> {
            match message {
                ANSWER => Some(wparam as LRESULT + 1),
                CLOSE_ITSELF => {
                    // SAFETY: the window belongs to this thread.
                    unsafe { DestroyWindow(window) };
                    assert!(!self.dropped.get(), "the handler must outlive its own message");
                    Some(7)
                }
                PANIC => panic!("expected by the test"),
                _ => None,
            }
        }
    }

    impl Drop for Probe {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    /// Message-only windows are never visible.
    fn invisible_window() -> (Window, Rc<Cell<bool>>) {
        let dropped = Rc::new(Cell::new(false));
        let spec =
            WindowSpec { class_name: "ToolOsWindowTest", owner: HWND_MESSAGE, ..WindowSpec::default() };
        (Window::create(&spec, Probe { dropped: dropped.clone() }).unwrap(), dropped)
    }

    fn send(window: &Window, message: u32, wparam: WPARAM) -> LRESULT {
        // SAFETY: the window belongs to this thread and the messages carry no pointers.
        unsafe { SendMessageW(window.handle(), message, wparam, 0) }
    }

    #[test]
    fn handler_answers_and_is_dropped_with_the_window() {
        let (window, dropped) = invisible_window();
        assert_eq!(send(&window, ANSWER, 41), 42);
        assert!(!dropped.get());
        drop(window);
        assert!(dropped.get());
    }

    #[test]
    fn handler_may_destroy_its_own_window() {
        let (window, dropped) = invisible_window();
        assert_eq!(send(&window, CLOSE_ITSELF, 0), 7);
        assert!(dropped.get());
        drop(window);
    }

    #[test]
    fn panic_in_a_handler_does_not_end_the_program() {
        let (window, _) = invisible_window();
        assert_eq!(send(&window, PANIC, 0), 0);
        assert_eq!(send(&window, ANSWER, 1), 2);
    }
}
