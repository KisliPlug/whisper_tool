use std::io;

use tool_core::screen::ScreenError;

/// Text of an error for log lines and popups: `[WinError 5] Access is denied.`
///
/// The number comes first because it is what people search for, and it stays the same in every language.
pub fn error_text(error: &io::Error) -> String {
    const FAMILY: &str = if cfg!(windows) { "WinError" } else { "Errno" };
    let text = error.to_string();
    match error.raw_os_error() {
        // Not every call of the system says why it has failed. The text of this number would tell of a success.
        Some(0) => "the system gives no reason".to_owned(),
        Some(code) => {
            let suffix = format!(" (os error {code})");
            format!("[{FAMILY} {code}] {}", text.strip_suffix(&suffix).unwrap_or(&text))
        }
        None => text,
    }
}

/// [`error_text`] as the reason why something with the screen did not work.
pub fn screen_error(error: &io::Error) -> ScreenError {
    ScreenError::new(error_text(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_errors_start_with_their_number() {
        let text = error_text(&io::Error::from_raw_os_error(5));
        let prefix = if cfg!(windows) { "[WinError 5] " } else { "[Errno 5] " };
        assert!(text.starts_with(prefix), "{text}");
        assert!(!text.contains("os error"), "{text}");
    }

    #[test]
    fn a_failure_without_a_number_does_not_look_like_a_success() {
        assert_eq!(error_text(&io::Error::from_raw_os_error(0)), "the system gives no reason");
    }

    #[test]
    fn other_errors_keep_their_text() {
        assert_eq!(error_text(&io::Error::other("no device")), "no device");
    }

    #[test]
    fn errors_with_the_screen_have_the_same_text() {
        let error = io::Error::from_raw_os_error(5);
        assert_eq!(screen_error(&error).to_string(), error_text(&error));
    }
}
