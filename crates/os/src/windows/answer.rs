//! What the functions of Windows answer.

use std::io;

use windows_sys::core::BOOL;

/// For functions that answer with zero when they have failed. Nothing may be called in between, because every
/// call can replace the reason that Windows keeps.
pub fn check(answer: BOOL) -> io::Result<()> {
    if answer == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, SetLastError};

    use super::*;

    #[test]
    fn zero_is_a_failure_with_the_reason_that_windows_keeps() {
        // SAFETY: the call only stores a number for this thread.
        unsafe { SetLastError(ERROR_ACCESS_DENIED) };
        let error = check(0).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32));
    }

    #[test]
    fn every_other_answer_is_a_success() {
        assert!(check(1).is_ok());
        assert!(check(-1).is_ok());
    }
}
