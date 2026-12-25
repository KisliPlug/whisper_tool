//! The thread that all windows belong to.

use std::io;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use tool_core::input_level::InputLevel;
use tool_core::tray::TrayCommand;
use tool_os::windows::{Window, run_message_loop};

use crate::control_window::ControlWindow;
use crate::overlay::{MainMonitor, Overlays, Screen};
use crate::tray::menu::TrayPaths;
use crate::tray::{DesktopViewer, Taskbar, TrayPorts, TrayView};
use crate::ui::Ui;

pub struct UiOptions {
    /// What the level meter shows.
    pub level: Arc<InputLevel>,
    pub paths: TrayPaths,
    /// Runs on this thread, so it must not wait for anything.
    pub on_command: Box<dyn Fn(TrayCommand) + Send>,
}

/// Popups, the recording indicator and the tray icon. It stays on the thread that has created it.
///
/// Dropping it closes all windows and removes the icon.
pub struct UiThread {
    control_window: Window,
    ui: Ui,
}

impl UiThread {
    /// Shows the icon. Everything else waits for [`UiThread::run`].
    pub fn new(options: UiOptions) -> io::Result<Self> {
        let ports = TrayPorts { area: Box::new(Taskbar), viewer: Box::new(DesktopViewer) };
        Self::with_ports(options, Box::new(MainMonitor), ports)
    }

    fn with_ports(options: UiOptions, screen: Box<dyn Screen>, ports: TrayPorts) -> io::Result<Self> {
        let UiOptions { level, paths, on_command } = options;
        let on_command: Rc<dyn Fn(TrayCommand)> = Rc::new(on_command);
        let (sender, commands) = mpsc::channel();
        let overlays = Overlays::new(screen, level)?;
        let tray = TrayView::new(ports, &paths, Rc::clone(&on_command))?;
        let control_window = ControlWindow::create(commands, overlays, tray, on_command)?;
        let ui = Ui::new(sender, control_window.handle());
        Ok(Self { control_window, ui })
    }

    pub fn handle(&self) -> Ui {
        self.ui.clone()
    }

    /// Returns after [`Ui::quit`] or at the end of the session.
    pub fn run(self) -> io::Result<()> {
        let result = run_message_loop();
        drop(self.control_window);
        result
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;
    use std::thread;
    use std::time::Duration;

    use tool_core::notification::{Notification, Notifier};
    use tool_core::recording_indicator::RecordingIndicator;
    use tool_core::recording_mode::RecordingMode;
    use tool_core::tray::{BalloonKind, Tray, TrayStatus};
    use windows_sys::Win32::Foundation::WPARAM;
    use windows_sys::Win32::UI::Shell::{NIM_ADD, NIM_MODIFY, NIM_SETVERSION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_CLOSE, WM_ENDSESSION, WM_TIMER};

    use super::*;
    use crate::fakes::{Delay, FakeScreen, FakeTaskbar, FakeViewer, tray_paths};
    use crate::inspection::exists;
    use crate::messages::WAKE_UP;
    use crate::timer;

    struct Desktop {
        ui_thread: UiThread,
        screen: FakeScreen,
        taskbar: FakeTaskbar,
        /// What the application has been asked to do.
        commands: Receiver<TrayCommand>,
    }

    impl Desktop {
        fn new() -> Self {
            Self::with_taskbar(FakeTaskbar::default())
        }

        fn with_taskbar(taskbar: FakeTaskbar) -> Self {
            let screen = FakeScreen::default();
            let viewer = Box::new(FakeViewer::default());
            let ports = TrayPorts { area: Box::new(taskbar.clone()), viewer };
            let (sender, commands) = mpsc::channel();
            let on_command = Box::new(move |command| sender.send(command).unwrap());
            let options = UiOptions { level: Arc::default(), paths: tray_paths(), on_command };
            let ui_thread = UiThread::with_ports(options, Box::new(screen.clone()), ports).unwrap();
            Self { ui_thread, screen, taskbar, commands }
        }

        fn send(&self, message: u32, wparam: WPARAM) {
            let window = self.ui_thread.control_window.handle();
            // SAFETY: the window belongs to this thread, and the messages carry numbers only.
            unsafe { SendMessageW(window, message, wparam, 0) };
        }

        /// Lets the timer reach its end without waiting for it. `false` when none is running.
        fn tick(&self) -> bool {
            let window = self.ui_thread.control_window.handle();
            let is_running = timer::stop(window).is_ok();
            if is_running {
                timer::start(window, Duration::from_secs(60)).unwrap();
                self.send(WM_TIMER, 0);
            }
            is_running
        }
    }

    #[test]
    fn a_popup_from_before_the_start_is_shown() {
        let Desktop { ui_thread, screen, .. } = Desktop::new();
        let ui = ui_thread.handle();
        Notifier::show(&ui, Notification::failure("Voice Input Failed", "There is no model."));
        ui.quit();
        ui_thread.run().unwrap();
        assert!(!exists(screen.revealed_window()));
    }

    #[test]
    fn commands_of_another_thread_are_carried_out_in_order() {
        let Desktop { ui_thread, screen, taskbar, .. } = Desktop::new();
        let ui = ui_thread.handle();
        let application = thread::spawn(move || {
            ui.set_status(TrayStatus::Running { process_id: 4242 });
            RecordingIndicator::show(&ui, RecordingMode::Voice, Some("HP 320"));
            ui.hide();
            ui.balloon("Microphone", "Voice input follows config.yaml again.", BalloonKind::Info);
            ui.quit();
        });
        ui_thread.run().unwrap();
        application.join().unwrap();
        let expected = [
            r#"add "Whisper: starting...""#,
            "version 4",
            r#"modify "Whisper: running pid 4242""#,
            r#"modify balloon 1 "Microphone" "Voice input follows config.yaml again.""#,
            "delete",
        ];
        assert_eq!(taskbar.take_log(), expected);
        assert!(!exists(screen.revealed_window()));
    }

    #[test]
    fn nothing_is_shown_after_the_last_command() {
        let Desktop { ui_thread, screen, .. } = Desktop::new();
        let ui = ui_thread.handle();
        ui.quit();
        Notifier::show(&ui, Notification::default());
        ui_thread.run().unwrap();
        assert!(screen.take_revealed().is_empty());
    }

    #[test]
    fn calls_after_the_end_do_nothing() {
        let Desktop { ui_thread, screen, taskbar, .. } = Desktop::new();
        let ui = ui_thread.handle();
        drop(ui_thread);
        assert_eq!(taskbar.take_log().last().unwrap(), "delete");
        Notifier::show(&ui, Notification::default());
        ui.set_status(TrayStatus::Stopping);
        ui.quit();
        assert!(screen.take_revealed().is_empty() && taskbar.take_log().is_empty());
    }

    #[test]
    fn a_failure_does_not_end_the_user_interface() {
        let Desktop { ui_thread, screen, taskbar, .. } = Desktop::new();
        screen.break_down();
        let ui = ui_thread.handle();
        Notifier::show(&ui, Notification::default());
        ui.set_status(TrayStatus::Failed);
        ui.quit();
        ui_thread.run().unwrap();
        assert!(taskbar.take_log().iter().any(|message| message == r#"modify "Whisper: failed""#));
    }

    /// Otherwise the icon would be missing, or a right click on it would do nothing.
    #[test]
    fn a_busy_taskbar_is_asked_until_it_has_the_whole_icon() {
        let delays = [(NIM_ADD, Delay::Lost), (NIM_ADD, Delay::TooLate), (NIM_SETVERSION, Delay::Lost)];
        for (message, delay) in delays {
            let taskbar = FakeTaskbar::default();
            taskbar.be_busy(message, delay);
            let desktop = Desktop::with_taskbar(taskbar);
            desktop.taskbar.take_log();
            desktop.taskbar.be_busy(NIM_SETVERSION, Delay::Lost);
            assert!(desktop.tick());
            assert_ne!(desktop.taskbar.take_log().last().unwrap(), "version 4");
            assert!(desktop.tick());
            assert_eq!(desktop.taskbar.take_log().last().unwrap(), "version 4");
            assert!(!desktop.tick());
        }
    }

    #[test]
    fn a_status_that_the_taskbar_has_missed_is_shown_later() {
        let desktop = Desktop::new();
        desktop.taskbar.take_log();
        desktop.taskbar.be_busy(NIM_MODIFY, Delay::Lost);
        desktop.ui_thread.handle().set_status(TrayStatus::Failed);
        desktop.send(WAKE_UP, 0);
        assert!(desktop.taskbar.take_log().is_empty());
        assert!(desktop.tick());
        assert_eq!(desktop.taskbar.take_log(), [r#"modify "Whisper: failed""#, "version 4"]);
    }

    #[test]
    fn a_request_to_close_stops_the_application_first() {
        let desktop = Desktop::new();
        desktop.send(WM_CLOSE, 0);
        assert_eq!(desktop.commands.try_recv(), Ok(TrayCommand::Stop));
        assert!(exists(desktop.ui_thread.control_window.handle()));
    }

    #[test]
    fn the_end_of_the_session_stops_the_application() {
        let desktop = Desktop::new();
        let session_goes_on = 0;
        desktop.send(WM_ENDSESSION, session_goes_on);
        assert!(desktop.commands.try_recv().is_err());

        desktop.ui_thread.handle().quit();
        desktop.send(WM_ENDSESSION, 1);
        let Desktop { ui_thread, commands, .. } = desktop;
        ui_thread.run().unwrap();
        assert_eq!(commands.iter().collect::<Vec<_>>(), [TrayCommand::Stop, TrayCommand::Stop]);
    }
}
