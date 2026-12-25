//! Lets a thread work in the background.

/// Everything else goes first when the processor is busy, a dictation above all.
#[cfg(windows)]
pub(crate) fn lower_thread_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: the handle always means the calling thread and needs no closing. If the call fails, the
    // work is done at normal priority, which is no error.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// Recording exists only on Windows so far.
#[cfg(not(windows))]
pub(crate) fn lower_thread_priority() {}
