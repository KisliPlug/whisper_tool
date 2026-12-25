//! Waiting in a thread that has windows.

use std::thread::{self, JoinHandle};

/// Returns what the thread returns. Meanwhile the windows of the calling thread go on answering questions of the
/// system and of other programs, which would wait for them otherwise. Mouse and keyboard stay in their queue.
pub fn join_while_answering<T>(thread: JoinHandle<T>) -> thread::Result<T> {
    #[cfg(windows)]
    crate::windows::answer_until_end_of(&thread);
    thread.join()
}
