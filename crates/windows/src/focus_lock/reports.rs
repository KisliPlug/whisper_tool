//! What the log and the user are told about the setting of Windows.

use tool_core::focus_guard::FocusReport;

use super::{Found, PROTECTED};

pub(super) fn enabled_at_start(found: Found) -> FocusReport {
    FocusReport::enabled_at_start(&change(found), message(found))
}

pub(super) fn enabled(found: Found) -> FocusReport {
    FocusReport::enabled(&change(found), message(found))
}

/// For the log.
fn change(found: Found) -> String {
    match found {
        Found::Unprotected { timeout } => format!("prev_timeout={timeout}ms new_timeout={PROTECTED}ms"),
        Found::Leftover => format!("adopted existing timeout={PROTECTED}ms"),
        Found::Foreign { timeout } => format!("kept existing timeout={timeout}ms"),
    }
}

fn message(found: Found) -> String {
    match found {
        Found::Unprotected { timeout } => {
            format!("Foreground lock timeout changed from {timeout}ms to {PROTECTED}ms.")
        }
        Found::Leftover => "Protection was already active from a previous session. \
                            This run adopted it and will restore it cleanly on exit."
            .to_owned(),
        Found::Foreign { timeout } => {
            format!("Foreground lock timeout is already {timeout}ms. Nothing was changed.")
        }
    }
}

pub(super) fn disabled(before: u32, after: u32) -> FocusReport {
    let change = format!("prev_timeout={before}ms restored={after}ms");
    FocusReport::disabled(&change, format!("Foreground lock timeout restored from {before}ms to {after}ms."))
}
