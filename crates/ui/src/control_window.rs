//! The hidden window that receives the commands of the program and the messages of the system.

use std::io;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use tool_core::tray::TrayCommand;
use tool_os::windows::{Window, WindowHandler, WindowSpec};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EndMenu, PostQuitMessage, WM_CLOSE, WM_ENDSESSION};

use crate::messages::WAKE_UP;
use crate::overlay::Overlays;
use crate::report::report_failure;
use crate::tray::TrayView;
use crate::ui::UiCommand;

pub(crate) struct ControlWindow {
    /// `None` after the last command. From then on the other threads cannot send any more.
    commands: Option<Receiver<UiCommand>>,
    overlays: Overlays,
    tray: TrayView,
    on_command: Rc<dyn Fn(TrayCommand)>,
}

impl ControlWindow {
    /// Adds the icon to the taskbar, too.
    ///
    /// The window is never visible. A message-only window would not do, because Windows does not tell
    /// those about the end of the session or about a new taskbar.
    pub(crate) fn create(
        commands: Receiver<UiCommand>,
        overlays: Overlays,
        tray: TrayView,
        on_command: Rc<dyn Fn(TrayCommand)>,
    ) -> io::Result<Window> {
        let spec = WindowSpec {
            class_name: "WhisperToolControl",
            title: "Whisper Screen Tools",
            ..WindowSpec::default()
        };
        Window::create(&spec, Self { commands: Some(commands), overlays, tray, on_command })
    }

    fn perform_commands(&mut self) {
        while let Some(Ok(command)) = self.commands.as_ref().map(Receiver::try_recv) {
            self.perform(command);
        }
    }

    fn perform(&mut self, command: UiCommand) {
        let (action, result) = match command {
            UiCommand::ShowPopup(notification) => ("show a popup", self.overlays.show_popup(&notification)),
            UiCommand::ShowIndicator { mode, device_label } => {
                ("show the recording indicator", self.overlays.show_indicator(mode, device_label.as_deref()))
            }
            UiCommand::HideIndicator => return self.overlays.hide_indicator(),
            UiCommand::SetStatus(status) => ("show the status", self.tray.set_status(status)),
            UiCommand::ShowBalloon { title, text, kind } => {
                ("show a balloon", self.tray.show_balloon(&title, &text, kind))
            }
            UiCommand::SetMicrophones(menu) => ("list the microphones", self.tray.set_microphones(&menu)),
            UiCommand::Quit => return self.finish(),
        };
        report_failure(action, result);
    }

    /// Windows ends the program as soon as it has the answer, or after five seconds without one.
    fn end_session(&mut self) {
        const LIMIT: Duration = Duration::from_secs(4);
        (self.on_command)(TrayCommand::Stop);
        // There is no time to finish an export. The second command gives it up.
        (self.on_command)(TrayCommand::Stop);
        if let Some(commands) = &self.commands {
            wait_for_quit(commands, LIMIT);
        }
        self.finish();
    }

    fn finish(&mut self) {
        self.commands = None;
        leave_message_loop();
    }
}

impl WindowHandler for ControlWindow {
    fn handle(&mut self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WAKE_UP => self.perform_commands(),
            // Another program asks this one to end, for example `taskkill` without `/F`.
            WM_CLOSE => (self.on_command)(TrayCommand::Stop),
            WM_ENDSESSION if wparam != 0 => self.end_session(),
            _ => return self.tray.handle(window, message, wparam, lparam),
        }
        Some(0)
    }
}

/// Everything else in the queue comes too late to be seen.
fn wait_for_quit(commands: &Receiver<UiCommand>, limit: Duration) {
    let end = Instant::now() + limit;
    loop {
        match commands.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(UiCommand::Quit) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

/// Works also while the menu is open, which has a message loop of its own.
fn leave_message_loop() {
    // `EndMenu` fails when there is no open menu, and then there is nothing to do.
    // SAFETY: both functions concern this thread only.
    unsafe {
        EndMenu();
        PostQuitMessage(0);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    #[test]
    fn the_end_of_the_session_waits_for_the_application() {
        let (sender, commands) = mpsc::channel();
        let finished = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                sender.send(UiCommand::HideIndicator).unwrap();
                finished.store(true, Ordering::SeqCst);
                sender.send(UiCommand::Quit).unwrap();
            });
            wait_for_quit(&commands, Duration::from_secs(60));
            assert!(finished.load(Ordering::SeqCst));
        });
    }

    #[test]
    fn an_application_that_hangs_does_not_stop_the_end_of_the_session() {
        let (_sender, commands) = mpsc::channel();
        wait_for_quit(&commands, Duration::ZERO);
    }
}
