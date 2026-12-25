//! Writing texts and files to the clipboard.

mod payload;
mod system;
mod writer;

use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};
use std::{io, thread};

use tool_core::clipboard::Clipboard;
use tool_core::mutex::lock;

use crate::system_calls::SystemCalls;
pub(crate) use writer::ClipboardWriter;
#[cfg(test)]
pub(crate) use writer::{ClipboardCalls, GlobalMemory};

/// Longer than a change takes, also when another program keeps the clipboard open for a moment.
const TURN_LIMIT: Duration = Duration::from_secs(1);
const TURN_POLL: Duration = Duration::from_millis(10);

/// The only writer to the clipboard in this program. One change waits for the other.
pub struct SystemClipboard {
    writer: Mutex<ClipboardWriter>,
    /// How many insertions need the content as it is.
    insertions: Mutex<u32>,
    insertion_ended: Condvar,
}

/// As long as it lives, everybody but the insertion waits with their changes.
pub(crate) struct Reservation<'a>(&'a SystemClipboard);

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        *lock(&self.0.insertions) -= 1;
        self.0.insertion_ended.notify_all();
    }
}

impl SystemClipboard {
    pub fn new() -> Self {
        Self::with_writer(ClipboardWriter::new(SystemCalls))
    }

    pub(crate) fn with_writer(writer: ClipboardWriter) -> Self {
        Self { writer: Mutex::new(writer), insertions: Mutex::new(0), insertion_ended: Condvar::new() }
    }

    /// For pasting: a window reads the clipboard only when it gets the paste keys, so nobody else may write to
    /// it before. The others wait without a limit. Whoever reserves must let go even if the window hangs.
    pub(crate) fn reserve(&self) -> Reservation<'_> {
        *lock(&self.insertions) += 1;
        Reservation(self)
    }

    /// For the insertion itself. A change can hang in another program, so nobody waits for its end for ever.
    pub(crate) fn writer(&self) -> io::Result<MutexGuard<'_, ClipboardWriter>> {
        let deadline = Instant::now() + TURN_LIMIT;
        loop {
            match self.writer.try_lock() {
                Ok(writer) => return Ok(writer),
                // The writer has no state, so a panic cannot leave it half changed.
                Err(TryLockError::Poisoned(writer)) => return Ok(writer.into_inner()),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => thread::sleep(TURN_POLL),
                Err(TryLockError::WouldBlock) => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "the clipboard is in use"));
                }
            }
        }
    }

    /// For everybody else.
    fn writer_after_insertions(&self) -> io::Result<MutexGuard<'_, ClipboardWriter>> {
        let insertions = lock(&self.insertions);
        // An insertion that begins now waits until the writer is taken, and then writes its text afterwards.
        let _none = self
            .insertion_ended
            .wait_while(insertions, |insertions| *insertions > 0)
            .unwrap_or_else(PoisonError::into_inner);
        self.writer()
    }
}

impl Default for SystemClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipboard for SystemClipboard {
    fn set_text(&self, text: &str) -> io::Result<()> {
        self.writer_after_insertions()?.write_text(text).map_err(|error| error.reason)
    }

    fn set_files(&self, files: &[PathBuf]) -> io::Result<()> {
        self.writer_after_insertions()?.write_files(files).map_err(|error| error.reason)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::recorded_system::RecordedSystem;

    #[test]
    fn callers_get_the_error_of_the_system() {
        const ACCESS_DENIED: i32 = 5;
        let system = RecordedSystem::new(&json!({"set_clipboard_ok": false, "last_error": ACCESS_DENIED}));
        let clipboard = SystemClipboard::with_writer(ClipboardWriter::new(system));
        let results = [clipboard.set_text("text"), clipboard.set_files(&["C:/a.png".into()])];
        for result in results {
            assert_eq!(result.unwrap_err().raw_os_error(), Some(ACCESS_DENIED));
        }
    }

    #[test]
    fn a_change_that_hangs_does_not_block_the_next_one_for_ever() {
        let system = RecordedSystem::new(&json!({}));
        let clipboard = SystemClipboard::with_writer(ClipboardWriter::new(system.clone()));
        let hanging = clipboard.writer().unwrap();
        let error = clipboard.set_files(&["C:/a.png".into()]).unwrap_err();
        assert_eq!(error.to_string(), "the clipboard is in use");
        drop(hanging);
        clipboard.set_files(&["C:/a.png".into()]).unwrap();
        assert_eq!(system.trace.count("SetClipboardData"), 1);
    }
}
