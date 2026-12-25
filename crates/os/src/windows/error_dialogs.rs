//! Message boxes that Windows opens by itself.

use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode};

/// Call it before the start of a program that nobody watches. When one of its libraries is missing, the
/// program then ends with an exit code. Otherwise a message box would wait for a click, and we for the program.
///
/// The setting belongs to this whole process, and every program that it starts takes it over.
pub fn suppress_error_dialogs() {
    // SAFETY: both functions only read or write a number that belongs to this process.
    unsafe { SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_added_to_the_present_ones() {
        // SAFETY: see above.
        let before = unsafe { GetErrorMode() };
        suppress_error_dialogs();
        // SAFETY: see above.
        assert_eq!(unsafe { GetErrorMode() }, before | SEM_FAILCRITICALERRORS);
    }
}
