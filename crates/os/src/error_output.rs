//! The error output of the program, which its libraries use as well.

use std::fs::File;
use std::io::{self, Write};
use std::process::Stdio;

/// Writes a line in one piece. It goes on when nobody reads the output any more.
pub fn write_line(line: &str) {
    let line = format!("{line}\n");
    let _ = match original() {
        Some(mut output) => output.write_all(line.as_bytes()),
        None => io::stderr().write_all(line.as_bytes()),
    };
}

/// For a process that writes to the error output of this program.
pub fn inherit() -> Stdio {
    let copy = original().and_then(|output| output.try_clone().ok());
    copy.map_or_else(Stdio::inherit, Stdio::from)
}

/// Hides what is written to the error output while `work` runs, by any thread.
///
/// Only the other functions of this module still reach it.
#[cfg(unix)]
pub fn silence<T>(work: impl FnOnce() -> T) -> T {
    let _silence = Silence::begin();
    work()
}

/// The error output as it was before the first silence.
#[cfg(unix)]
fn original() -> Option<&'static File> {
    use std::os::fd::AsFd;
    use std::sync::LazyLock;

    static ORIGINAL: LazyLock<Option<File>> =
        LazyLock::new(|| io::stderr().as_fd().try_clone_to_owned().ok().map(File::from));
    ORIGINAL.as_ref()
}

/// Elsewhere nothing changes the error output.
#[cfg(not(unix))]
fn original() -> Option<&'static File> {
    None
}

/// Ends when it is dropped. It keeps the way back.
#[cfg(unix)]
struct Silence(&'static File);

#[cfg(unix)]
impl Silence {
    /// `None` when the system refuses it. Some messages too many do no harm.
    fn begin() -> Option<Self> {
        let original = original()?;
        let nowhere = File::options().write(true).open("/dev/null").ok()?;
        rustix::stdio::dup2_stderr(nowhere).ok()?;
        Some(Self(original))
    }
}

#[cfg(unix)]
impl Drop for Silence {
    fn drop(&mut self) {
        // Both files are open, so there is no reason why it could fail.
        let _ = rustix::stdio::dup2_stderr(self.0);
    }
}
