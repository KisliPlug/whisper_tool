//! Panics of worker threads as errors.

use std::any::Any;

use tool_core::screen::ScreenError;

/// The text of a caught panic. The panic itself has already been written to the log by the panic hook.
pub(crate) fn panic_error(panic: &(dyn Any + Send)) -> ScreenError {
    let text = panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown reason".to_owned());
    ScreenError::new(format!("internal error: {text}"))
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    #[test]
    fn both_kinds_of_panic_texts_are_kept() {
        let number = 7;
        let formatted = catch_unwind(|| panic!("number {number}")).unwrap_err();
        assert_eq!(panic_error(formatted.as_ref()).to_string(), "internal error: number 7");
        let plain = catch_unwind(|| panic!("plain")).unwrap_err();
        assert_eq!(panic_error(plain.as_ref()).to_string(), "internal error: plain");
    }
}
