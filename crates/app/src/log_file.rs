//! The logs that outlive the program: `activity.log` and `whisper-tray.log`. They only grow.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clock::{LocalTime, WallClock};
use tool_core::mutex::lock;
use tool_os::{error_output, error_text};

const LINE_END: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// `activity.log`: what the user has done and what came out of it.
pub struct ActivityLogFile(RecordFile);

impl ActivityLogFile {
    /// Opens the file, or creates it together with its folder.
    pub fn create(path: &Path, clock: Arc<dyn WallClock>) -> io::Result<Self> {
        RecordFile::create(path, clock).map(Self)
    }
}

impl ActivityLog for ActivityLogFile {
    fn write(&self, severity: Severity, line: &str) {
        let level = match severity {
            Severity::Info => "INFO",
            Severity::Warning => "WARNING",
            Severity::Error => "ERROR",
            Severity::Critical => "CRITICAL",
        };
        self.0.append(|time| format!("{time} | {level:<5} | {line}\n"));
    }
}

/// `whisper-tray.log`: starts, stops and what went wrong before `activity.log` could be opened.
pub struct TrayLog(RecordFile);

impl TrayLog {
    /// Opens the file, or creates it together with its folder.
    pub fn create(path: &Path, clock: Arc<dyn WallClock>) -> io::Result<Self> {
        let records = RecordFile::create(path, clock)?;
        records.mark_as_unicode()?;
        Ok(Self(records))
    }

    pub fn line(&self, text: &str) {
        self.0.append(|time| format!("[{time}] {text}\n"));
    }
}

/// Windows refuses to delete or rename the file as long as it is open. Otherwise all later records would go into a
/// deleted file, and nobody would notice.
#[cfg(windows)]
fn options() -> OpenOptions {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    let mut options = OpenOptions::new();
    options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    options
}

/// Other systems let everybody delete an open file.
#[cfg(not(windows))]
fn options() -> OpenOptions {
    OpenOptions::new()
}

/// A file to which several threads add records.
struct RecordFile {
    file: Mutex<File>,
    clock: Arc<dyn WallClock>,
}

impl RecordFile {
    fn create(path: &Path, clock: Arc<dyn WallClock>) -> io::Result<Self> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let file = options().append(true).create(true).open(path)?;
        Ok(Self { file: Mutex::new(file), clock })
    }

    /// Older versions of Notepad and PowerShell read a file without this mark in the code page of the system.
    fn mark_as_unicode(&self) -> io::Result<()> {
        let mut file = lock(&self.file);
        if file.metadata()?.len() == 0 { file.write_all("\u{feff}".as_bytes()) } else { Ok(()) }
    }

    /// The record reaches the file at once and in one piece: a crash loses nothing, and two threads never mix their
    /// lines.
    fn append(&self, record: impl FnOnce(LocalTime) -> String) {
        // A panic is written to this file too, so nothing that can panic may happen while it is locked.
        let record = record(self.clock.now()).replace('\n', LINE_END);
        let mut file = lock(&self.file);
        if let Err(error) = file.write_all(record.as_bytes()) {
            // A full disk must not stop a dictation.
            error_output::write_line(&format!("a log record is lost: {}", error_text(&error)));
        }
    }
}

#[cfg(test)]
mod tests {
    use tool_os::SystemClock;

    use super::*;

    #[test]
    fn a_record_that_cannot_be_written_stops_nobody() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("read-only.log");
        fs::write(&path, "before").unwrap();
        let file = Mutex::new(File::open(&path).unwrap());
        ActivityLogFile(RecordFile { file, clock: Arc::new(SystemClock) }).info("lost");
        assert_eq!(fs::read_to_string(&path).unwrap(), "before");
    }
}
