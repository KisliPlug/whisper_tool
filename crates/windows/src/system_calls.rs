//! The operating system behind the traits of this crate.

use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::GetLastError;

/// Implements every trait that separates decisions from system calls. Tests put a recording in its place.
#[derive(Clone, Copy)]
pub(crate) struct SystemCalls;

/// The number of the last failure on this thread. Ask for it before anything else is called.
pub(crate) fn last_error() -> u32 {
    // SAFETY: the call has no preconditions.
    unsafe { GetLastError() }
}

pub(crate) trait Pause {
    fn pause(&self, time: Duration);
}

impl Pause for SystemCalls {
    fn pause(&self, time: Duration) {
        thread::sleep(time);
    }
}
