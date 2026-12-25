//! Where status lines and error messages go.
//!
//! A Windows program without a console window starts with no output at all.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::io::IntoRawHandle;
use std::path::Path;

use tool_os::windows::check;
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE,
    SetStdHandle,
};

/// Writes into the console that this program was started from. Output that is already redirected, for example into a
/// file, stays as it is.
pub(crate) fn use_console() {
    // Without a console nobody has asked for the output.
    let _ = attach_to_parent();
}

fn attach_to_parent() -> io::Result<()> {
    let streams = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|stream| (stream, target(stream)));
    if streams.iter().all(|(_, target)| target.is_some()) {
        return Ok(());
    }
    // SAFETY: plain call without pointers.
    check(unsafe { AttachConsole(ATTACH_PARENT_PROCESS) })?;
    for (stream, target) in streams {
        match target {
            // The call above can replace it.
            Some(target) => connect(stream, target)?,
            None => redirect(stream, OpenOptions::new().read(true).write(true).open("CONOUT$")?)?,
        }
    }
    Ok(())
}

/// Starts two new log files. From here on everything that is printed goes there, also the report of a panic and
/// the error output of the recognition process.
pub(crate) fn use_log_files(output: &Path, errors: &Path) -> io::Result<()> {
    redirect(STD_OUTPUT_HANDLE, new_log(output)?)?;
    redirect(STD_ERROR_HANDLE, new_log(errors)?)
}

/// The log of the run before stays next to the new one: it may say why that run has ended.
fn new_log(path: &Path) -> io::Result<File> {
    // Fails when there is no older log, or when another program does not let go of it. Neither is a reason not to
    // start.
    let _ = fs::rename(path, path.with_extension("previous.log"));
    File::create(path)
}

/// Where the stream leads, if it leads anywhere.
fn target(stream: STD_HANDLE) -> Option<HANDLE> {
    // SAFETY: plain call without pointers.
    let handle = unsafe { GetStdHandle(stream) };
    (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(handle)
}

fn redirect(stream: STD_HANDLE, target: File) -> io::Result<()> {
    // The file stays open until the process ends, as the standard streams do.
    connect(stream, target.into_raw_handle())
}

fn connect(stream: STD_HANDLE, target: HANDLE) -> io::Result<()> {
    // SAFETY: the call only stores the handle.
    check(unsafe { SetStdHandle(stream, target) })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn the_reason_of_a_crash_outlives_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("whisper.err.log");
        for run in ["first", "second"] {
            write!(new_log(&path).unwrap(), "{run}").unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(fs::read_to_string(folder.path().join("whisper.err.previous.log")).unwrap(), "first");
    }
}
