//! The icon in the notification area and its menu.

pub mod dot_icon;
mod icon;
pub mod menu;
mod menu_window;
pub mod microphones;
mod native_menu;
pub mod status;
pub mod viewer;

use std::io;
use std::rc::Rc;
use std::time::Instant;

use tool_core::tray::{BalloonKind, MicrophoneMenu, TrayCommand, TrayStatus};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HMENU, RegisterWindowMessageW, WM_COMMAND, WM_CONTEXTMENU, WM_CREATE, WM_INITMENUPOPUP, WM_LBUTTONDBLCLK,
    WM_MBUTTONDBLCLK, WM_RBUTTONDBLCLK, WM_TIMER,
};
use windows_sys::core::w;

use crate::messages::ICON_EVENT;
use crate::report::report_failure;
use icon::TrayIcon;
pub(crate) use icon::{NotificationArea, Taskbar};
use menu::{MenuAction, TrayPaths, main_menu};
use menu_window::MenuWindow;
use microphones::{ListAge, loading_menu, microphone_menu};
use native_menu::NativeMenu;
use status::menu_text;
use viewer::Place;
pub(crate) use viewer::{DesktopViewer, Viewer};

/// The programs of the desktop that the tray works with.
pub(crate) struct TrayPorts {
    pub(crate) area: Box<dyn NotificationArea>,
    pub(crate) viewer: Box<dyn Viewer>,
}

/// Shows the state of the program and passes on what the user wants.
pub(crate) struct TrayView {
    icon: TrayIcon,
    /// Stands before the menu that it shows, because the fields are dropped in this order.
    menu_window: MenuWindow,
    menu: NativeMenu,
    list_age: ListAge,
    activity_log: Place,
    viewer: Box<dyn Viewer>,
    on_command: Rc<dyn Fn(TrayCommand)>,
    /// The number of the message that a new taskbar sends to all windows.
    taskbar_created: u32,
}

impl TrayView {
    pub(crate) fn new(
        ports: TrayPorts,
        paths: &TrayPaths,
        on_command: Rc<dyn Fn(TrayCommand)>,
    ) -> io::Result<Self> {
        let status = TrayStatus::Starting;
        let menu = NativeMenu::new(main_menu(status, paths), loading_menu())?;
        // SAFETY: the text ends with zero.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        if taskbar_created == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            icon: TrayIcon::new(ports.area, status)?,
            menu_window: MenuWindow::new(menu.handle())?,
            menu,
            list_age: ListAge::default(),
            activity_log: Place::Log(paths.activity_log.clone()),
            viewer: ports.viewer,
            on_command,
            taskbar_created,
        })
    }

    pub(crate) fn set_status(&mut self, status: TrayStatus) -> io::Result<()> {
        let menu = self.menu.set_status_text(&menu_text(status));
        self.icon.set_status(status).and(menu)
    }

    pub(crate) fn show_balloon(&mut self, title: &str, text: &str, kind: BalloonKind) -> io::Result<()> {
        self.icon.show_balloon(title, text, kind)
    }

    pub(crate) fn set_microphones(&mut self, menu: &MicrophoneMenu) -> io::Result<()> {
        self.list_age.list_arrived(menu);
        self.menu.set_microphones(microphone_menu(menu))
    }

    /// Answers the messages of the control window that concern the icon or the menu.
    pub(crate) fn handle(
        &mut self,
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match message {
            // A program without its icon is still useful: the hotkeys work.
            WM_CREATE => report_failure("show the tray icon", self.icon.add_to(window)),
            // The event is in the lower half, the number of the icon in the upper one.
            ICON_EVENT => self.on_icon_event(window, u32::from(lparam as u16), wparam),
            WM_INITMENUPOPUP => self.on_menu_opening(wparam as HMENU),
            WM_COMMAND => self.on_item_chosen(wparam),
            WM_TIMER => report_failure("stop the timer of the tray icon", self.icon.try_again()),
            _ if message == self.taskbar_created => {
                report_failure("show the tray icon again", self.icon.add_again());
            }
            _ => return None,
        }
        Some(0)
    }

    fn on_icon_event(&self, window: HWND, event: u32, position: WPARAM) {
        match event {
            WM_CONTEXTMENU => report_failure("open the menu", self.menu_window.open(window, position)),
            WM_LBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_RBUTTONDBLCLK => self.viewer.open(&self.activity_log),
            _ => {}
        }
    }

    fn on_menu_opening(&self, menu: HMENU) {
        if self.menu.is_microphone_list(menu) && self.list_age.is_outdated(Instant::now()) {
            (self.on_command)(TrayCommand::RefreshMicrophones);
        }
    }

    fn on_item_chosen(&self, item: usize) {
        match self.menu.action(item) {
            Some(MenuAction::Open(place)) => self.viewer.open(place),
            Some(MenuAction::Send(command)) => (self.on_command)(command.clone()),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::ptr;
    use std::time::Duration;

    use tool_core::tray::{MicrophoneChoice, MicrophoneName};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMenuItemID, GetSubMenu, MF_GRAYED, MSG, PM_REMOVE, PeekMessageW, WM_APP, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_RBUTTONUP,
    };

    use super::*;
    use crate::fakes::{FakeTaskbar, FakeViewer, tray_paths};
    use crate::inspection::menu_items;

    const MICROPHONE_ITEM: i32 = 4;

    struct Desktop {
        tray: TrayView,
        taskbar: FakeTaskbar,
        viewer: FakeViewer,
        commands: Rc<RefCell<Vec<TrayCommand>>>,
    }

    impl Desktop {
        fn new() -> Self {
            let (taskbar, viewer) = (FakeTaskbar::default(), FakeViewer::default());
            let ports = TrayPorts { area: Box::new(taskbar.clone()), viewer: Box::new(viewer.clone()) };
            let commands = Rc::new(RefCell::new(Vec::new()));
            let received = Rc::clone(&commands);
            let on_command = Rc::new(move |command: TrayCommand| received.borrow_mut().push(command));
            Self { tray: TrayView::new(ports, &tray_paths(), on_command).unwrap(), taskbar, viewer, commands }
        }

        fn send(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) {
            assert_eq!(self.tray.handle(ptr::null_mut(), message, wparam, lparam), Some(0));
        }

        /// What the taskbar reports about the only icon, whose number is 1.
        fn send_icon_event(&mut self, event: u32) {
            self.send(ICON_EVENT, 0x0438_0780, ((1 << 16) | event) as LPARAM);
        }

        /// Chooses items the way Windows reports it.
        fn choose(&mut self, menu: HMENU, positions: impl IntoIterator<Item = i32>) {
            for position in positions {
                // SAFETY: the menu exists.
                let item = unsafe { GetMenuItemID(menu, position) };
                self.send(WM_COMMAND, item as WPARAM, 0);
            }
        }

        fn microphone_list(&self) -> HMENU {
            // SAFETY: the menu exists.
            unsafe { GetSubMenu(self.tray.menu.handle(), MICROPHONE_ITEM) }
        }
    }

    fn microphones(names: &[&str]) -> MicrophoneMenu {
        let device = |name: &&str| MicrophoneName { name: (*name).to_owned(), is_default: false };
        MicrophoneMenu {
            devices: names.iter().map(device).collect(),
            listed_at: Some(Instant::now()),
            active: MicrophoneChoice::FromConfig,
            configured: None,
        }
    }

    #[test]
    fn a_new_taskbar_gets_the_icon_again() {
        let mut desktop = Desktop::new();
        assert!(desktop.taskbar.take_log().is_empty());
        desktop.send(WM_CREATE, 0, 0);
        let added = [r#"add "Whisper: starting...""#, "version 4"];
        assert_eq!(desktop.taskbar.take_log(), added);
        desktop.taskbar.forget_icon();
        desktop.send(desktop.tray.taskbar_created, 0, 0);
        assert_eq!(desktop.taskbar.take_log(), added);
    }

    /// The taskbar sends the same message then, but it still has the icon.
    #[test]
    fn another_scaling_of_the_main_monitor_is_no_failure() {
        let mut desktop = Desktop::new();
        desktop.send(WM_CREATE, 0, 0);
        desktop.taskbar.take_log();
        desktop.send(desktop.tray.taskbar_created, 0, 0);
        assert_eq!(desktop.taskbar.take_log(), [r#"modify "Whisper: starting...""#, "version 4"]);
    }

    #[test]
    fn a_double_click_opens_the_activity_log() {
        let mut desktop = Desktop::new();
        for click in [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONUP] {
            desktop.send_icon_event(click);
        }
        assert_eq!(desktop.viewer.take_opened(), []);
        for click in [WM_LBUTTONDBLCLK, WM_MBUTTONDBLCLK, WM_RBUTTONDBLCLK] {
            desktop.send_icon_event(click);
            assert_eq!(desktop.viewer.take_opened(), [Place::Log("activity".into())]);
        }
    }

    /// The menu itself would appear on the desktop, so the request for it is taken back here.
    #[test]
    fn a_right_click_asks_for_the_menu() {
        let mut desktop = Desktop::new();
        desktop.send_icon_event(WM_CONTEXTMENU);
        let mut request = MSG::default();
        // SAFETY: `request` is ours.
        let found = unsafe { PeekMessageW(&mut request, ptr::null_mut(), WM_APP, WM_APP, PM_REMOVE) };
        assert_ne!(found, 0);
        assert_eq!((request.wParam, request.lParam), (0, 0x0438_0780));
    }

    #[test]
    fn every_item_does_what_it_says() {
        let mut desktop = Desktop::new();
        desktop.choose(desktop.tray.menu.handle(), 0..=12);
        let folders = ["logs", "output"].map(|folder| Place::Folder(folder.into()));
        let logs = ["activity", "stdout", "stderr", "tray"].map(|log| Place::Log(log.into()));
        assert_eq!(desktop.viewer.take_opened(), [folders.as_slice(), &logs].concat());
        assert_eq!(desktop.commands.take(), [TrayCommand::Restart, TrayCommand::Stop]);
    }

    #[test]
    fn a_microphone_can_be_chosen() {
        let mut desktop = Desktop::new();
        desktop.tray.set_microphones(&microphones(&["HP 320", "Mic & Line"])).unwrap();
        desktop.choose(desktop.microphone_list(), [0, 1, 4, 6]);
        let expected = [
            TrayCommand::ChooseMicrophone(MicrophoneChoice::SystemDefault),
            TrayCommand::ChooseMicrophone(MicrophoneChoice::FromConfig),
            TrayCommand::ChooseMicrophone(MicrophoneChoice::Named("Mic & Line".to_owned())),
            TrayCommand::RefreshMicrophones,
        ];
        assert_eq!(desktop.commands.take(), expected);
    }

    #[test]
    fn only_an_outdated_list_of_microphones_is_requested() {
        let mut desktop = Desktop::new();
        let (menu, list) = (desktop.tray.menu.handle(), desktop.microphone_list());
        let commands_after_opening = |desktop: &mut Desktop, menu: HMENU| {
            desktop.send(WM_INITMENUPOPUP, menu as WPARAM, 0);
            desktop.commands.take()
        };
        assert_eq!(commands_after_opening(&mut desktop, menu), []);
        assert_eq!(commands_after_opening(&mut desktop, list), [TrayCommand::RefreshMicrophones]);
        desktop.tray.set_microphones(&microphones(&[])).unwrap();
        assert_eq!(commands_after_opening(&mut desktop, list), [TrayCommand::RefreshMicrophones]);
        let mut microphones = microphones(&["HP 320"]);
        desktop.tray.set_microphones(&microphones).unwrap();
        assert_eq!(commands_after_opening(&mut desktop, list), []);

        // The menu is new, for example because of a choice. The list in it is not.
        microphones.listed_at = Instant::now().checked_sub(Duration::from_secs(15));
        desktop.tray.set_microphones(&microphones).unwrap();
        assert_eq!(commands_after_opening(&mut desktop, list), [TrayCommand::RefreshMicrophones]);
    }

    #[test]
    fn icon_and_menu_show_the_status() {
        let mut desktop = Desktop::new();
        desktop.send(WM_CREATE, 0, 0);
        desktop.taskbar.take_log();
        desktop.tray.set_status(TrayStatus::Stopping).unwrap();
        assert_eq!(desktop.taskbar.take_log(), [r#"modify "Whisper: stopping""#]);
        let items = menu_items(desktop.tray.menu.handle());
        assert_eq!(items[0], ("Status: Whisper: stopping".to_owned(), MF_GRAYED));
    }

    #[test]
    fn other_messages_are_left_to_windows() {
        let mut desktop = Desktop::new();
        assert_eq!(desktop.tray.handle(ptr::null_mut(), WM_LBUTTONDOWN, 0, 0), None);
    }
}
