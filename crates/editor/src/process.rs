//! One running editor.

use std::io;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::thread;

use tool_core::screen::RgbImage;
use tool_os::command::detach_from_terminal;
use tool_os::error_output;
#[cfg(windows)]
use tool_os::windows::ProcessGroup;

use crate::exchange::send_screenshot;

/// The editor ends when this is dropped.
pub(crate) struct EditorProcess {
    child: Child,
    /// Ends the editor also when this program is killed: nobody would take the picture from it.
    #[cfg(windows)]
    group: ProcessGroup,
}

impl EditorProcess {
    /// Nobody sees the editor before it has a picture.
    pub(crate) fn start(program: &Path, session_folder: &Path) -> io::Result<Self> {
        let mut command = Command::new(program);
        command.arg(session_folder);
        command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(error_output::inherit());
        detach_from_terminal(&mut command);
        Self::spawn(&mut command)
    }

    /// Returns at once: an editor that hangs would never take the picture. Call it only once.
    pub(crate) fn show(&mut self, picture: Arc<RgbImage>) -> io::Result<()> {
        let input = self.child.stdin.take().expect("an editor shows one picture");
        #[cfg(windows)]
        allow_to_come_to_front(&self.child);
        let send = move || {
            // An editor that has ended does not take the picture. Its session will notice that.
            let _ = send_screenshot(&picture, input);
        };
        thread::Builder::new().name("editor-picture".to_owned()).spawn(send).map(drop)
    }

    #[cfg(windows)]
    fn spawn(command: &mut Command) -> io::Result<Self> {
        let group = ProcessGroup::new()?;
        let process = Self { child: command.spawn()?, group };
        process.group.add(&process.child)?;
        Ok(process)
    }

    #[cfg(not(windows))]
    fn spawn(command: &mut Command) -> io::Result<Self> {
        Ok(Self { child: command.spawn()? })
    }

    /// `None` as long as the editor is open.
    pub(crate) fn exit_status(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Ends the editor at once. What the user has not saved is lost.
    pub(crate) fn end(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        self.group.terminate()?;
        self.child.kill()
    }
}

impl Drop for EditorProcess {
    fn drop(&mut self) {
        // An editor that cannot be ended must not hold up this program. Otherwise the wait is short, and it
        // makes sure that the editor does not use its files any more.
        if self.end().is_ok() {
            let _ = self.child.wait();
        }
    }
}

/// Windows opens the window of another program behind the active one, unless the program in front allows
/// more. A refusal means that this program is not in front any more. The editor can be used all the same.
#[cfg(windows)]
fn allow_to_come_to_front(editor: &Child) {
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    // SAFETY: the call takes a number and touches no memory of this program.
    unsafe { AllowSetForegroundWindow(editor.id()) };
}
