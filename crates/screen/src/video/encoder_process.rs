//! A running program that turns the frames on its standard input into a video.

use std::io::{self, Read, Write};
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use tool_core::mutex::lock;
use tool_core::screen::ScreenError;
use tool_core::stop_switch::StopSwitch;
use tool_core::text::shorten;
use tool_os::screen_error;

/// The program ends together with this value, and also when the switch is stopped.
pub struct EncoderProcess {
    input: ChildStdin,
    messages: JoinHandle<String>,
    process: RunningProcess,
}

impl EncoderProcess {
    pub fn start(mut command: Command, stop: &StopSwitch) -> io::Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        run_in_background(&mut command);
        let mut child = command.spawn()?;
        let pipes = child.stdin.take().zip(child.stderr.take());
        let process = RunningProcess::new(child)?;
        let (input, stderr) = pipes.ok_or_else(|| io::Error::other("the program has no pipes"))?;
        // The program must never wait until somebody reads its messages.
        let reader = thread::Builder::new().name("encoder-messages".to_owned());
        let messages = reader.spawn(move || read_messages(stderr))?;
        let child = Arc::downgrade(&process.child);
        stop.on_stop(move || {
            if let Some(child) = child.upgrade() {
                kill(&child);
            }
        });
        Ok(Self { input, messages, process })
    }

    pub const fn input(&mut self) -> &mut impl Write {
        &mut self.input
    }

    /// Tells the program that there are no more frames, and waits until it has written the video.
    pub fn finish(self) -> Result<(), ScreenError> {
        let Self { input, messages, process } = self;
        drop(input);
        // The messages end when the program ends. Until then the lock has to be free for the stop.
        let messages = messages.join().unwrap_or_default();
        let status = lock(&process.child).wait();
        let status = status.map_err(|error| screen_error(&error))?;
        if status.success() {
            return Ok(());
        }
        let colon = if messages.is_empty() { "" } else { ": " };
        Err(ScreenError::new(format!("ffmpeg ended with {status}{colon}{messages}")))
    }
}

/// Kills the program when it is dropped, unless it has ended by itself.
struct RunningProcess {
    child: Arc<Mutex<Child>>,
    /// Ends the program also when this program crashes.
    #[cfg(windows)]
    _group: tool_os::windows::ProcessGroup,
}

impl RunningProcess {
    #[cfg(windows)]
    fn new(child: Child) -> io::Result<Self> {
        let child = Arc::new(Mutex::new(child));
        let grouped = tool_os::windows::ProcessGroup::new()
            .and_then(|group| group.add(&lock(&child)).map(|()| group))
            .inspect_err(|_| kill(&child))?;
        Ok(Self { child, _group: grouped })
    }

    #[cfg(not(windows))]
    fn new(child: Child) -> io::Result<Self> {
        Ok(Self { child: Arc::new(Mutex::new(child)) })
    }
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        kill(&self.child);
    }
}

/// Ends the program and waits until it is gone, so that its files can be deleted.
fn kill(child: &Mutex<Child>) {
    let mut child = lock(child);
    // Both calls fail only when the program has already ended.
    let _ = child.kill();
    let _ = child.wait();
}

/// No console window, and less processor time than everything the user is doing.
#[cfg(windows)]
fn run_in_background(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
    command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
}

#[cfg(not(windows))]
fn run_in_background(command: &mut Command) {
    tool_os::command::detach_from_terminal(command);
}

/// Returns the messages as one line that fits in a popup.
fn read_messages(mut stderr: ChildStderr) -> String {
    const KEPT_BYTES: u64 = 16 << 10;
    const SHOWN_CHARACTERS: usize = 300;
    let mut text = Vec::new();
    // What has arrived before an error is still worth showing.
    let _ = stderr.by_ref().take(KEPT_BYTES).read_to_end(&mut text);
    let _ = io::copy(&mut stderr, &mut io::sink());
    shorten(&String::from_utf8_lossy(&text), SHOWN_CHARACTERS)
}
