//! Stand-ins for the desktop. They only remember what they have been asked for.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::{
    NIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW,
};

use crate::inspection::field_text;
use crate::messages::ICON_EVENT;
use crate::overlay::Screen;
use crate::overlay::layout::Size;
use crate::tray::menu::TrayPaths;
use crate::tray::viewer::Place;
use crate::tray::{NotificationArea, Viewer};

/// A monitor whose windows stay invisible.
#[derive(Clone, Default)]
pub(crate) struct FakeScreen {
    revealed: Rc<RefCell<Vec<HWND>>>,
    broken: Rc<Cell<bool>>,
}

impl FakeScreen {
    /// The windows that should have become visible since the last call.
    pub(crate) fn take_revealed(&self) -> Vec<HWND> {
        self.revealed.take()
    }

    /// The only window that should have become visible since the last call.
    pub(crate) fn revealed_window(&self) -> HWND {
        let revealed = self.take_revealed();
        assert_eq!(revealed.len(), 1);
        revealed[0]
    }

    pub(crate) fn break_down(&self) {
        self.broken.set(true);
    }
}

impl Screen for FakeScreen {
    fn size(&self) -> Size {
        Size { width: 1920, height: 1080 }
    }

    fn dots_per_inch(&self) -> i32 {
        96
    }

    fn reveal(&self, window: HWND) -> io::Result<()> {
        if self.broken.get() {
            return Err(io::Error::other("no screen"));
        }
        self.revealed.borrow_mut().push(window);
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(crate) struct FakeViewer(Rc<RefCell<Vec<Place>>>);

impl FakeViewer {
    pub(crate) fn take_opened(&self) -> Vec<Place> {
        self.0.take()
    }
}

impl Viewer for FakeViewer {
    fn open(&self, place: &Place) {
        self.0.borrow_mut().push(place.clone());
    }
}

/// What a busy taskbar does with a message.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Delay {
    /// Nothing.
    Lost,
    /// Everything, but Windows has stopped waiting for the answer.
    TooLate,
}

#[derive(Clone, Default)]
pub(crate) struct FakeTaskbar {
    log: Rc<RefCell<Vec<String>>>,
    has_icon: Rc<Cell<bool>>,
    /// Concerns the next message of this kind.
    delay: Rc<Cell<Option<(u32, Delay)>>>,
}

impl FakeTaskbar {
    /// The accepted messages since the last call, for example `add "Whisper: failed"`.
    pub(crate) fn take_log(&self) -> Vec<String> {
        self.log.take()
    }

    /// `message` is one of the `NIM_` constants.
    pub(crate) fn be_busy(&self, message: u32, delay: Delay) {
        self.delay.set(Some((message, delay)));
    }

    /// As after a restart of the Explorer.
    pub(crate) fn forget_icon(&self) {
        self.has_icon.set(false);
    }
}

impl NotificationArea for FakeTaskbar {
    fn notify(&self, message: u32, icon: &NOTIFYICONDATAW) -> io::Result<()> {
        assert_eq!(icon.cbSize as usize, size_of::<NOTIFYICONDATAW>());
        assert_eq!((icon.uID, icon.uCallbackMessage), (1, ICON_EVENT));
        assert!(!icon.hIcon.is_null());
        let delay = match self.delay.get() {
            Some((kind, delay)) if kind == message => {
                self.delay.set(None);
                Some(delay)
            }
            _ => None,
        };
        // The taskbar refuses a second icon and changes of an unknown one.
        if delay == Some(Delay::Lost) || self.has_icon.get() == (message == NIM_ADD) {
            return Err(io::Error::other("not accepted"));
        }
        self.has_icon.set(message != NIM_DELETE);
        self.log.borrow_mut().push(describe(message, icon));
        if delay.is_some() { Err(io::Error::other("too late")) } else { Ok(()) }
    }
}

fn describe(message: u32, icon: &NOTIFYICONDATAW) -> String {
    let action = match message {
        NIM_ADD => "add",
        NIM_MODIFY => "modify",
        NIM_DELETE => return "delete".to_owned(),
        // SAFETY: both variants are plain numbers.
        NIM_SETVERSION => return format!("version {}", unsafe { icon.Anonymous.uVersion }),
        other => panic!("message {other}"),
    };
    if icon.uFlags & NIF_INFO == 0 {
        return format!("{action} {:?}", field_text(&icon.szTip));
    }
    let (title, text) = (field_text(&icon.szInfoTitle), field_text(&icon.szInfo));
    format!("{action} balloon {} {title:?} {text:?}", icon.dwInfoFlags)
}

pub(crate) fn tray_paths() -> TrayPaths {
    TrayPaths {
        logs_folder: "logs".into(),
        output_folder: "output".into(),
        activity_log: "activity".into(),
        stdout_log: "stdout".into(),
        stderr_log: "stderr".into(),
        tray_log: "tray".into(),
    }
}
