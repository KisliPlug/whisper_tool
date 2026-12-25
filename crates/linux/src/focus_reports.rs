//! What the log and the user are told about the option of Hyprland.
//!
//! The lines of the log have the same form on every system. Here `1ms` stands for an option that lets
//! programs take the focus and `0ms` for one that does not.

use tool_core::focus_guard::FocusReport;
use tool_core::notification::Notification;

use crate::focus_lock::FocusLockError;

/// `previous` is the value of the option before the lock, here and in [`enabled`].
pub(crate) fn enabled_at_start(previous: bool) -> FocusReport {
    let change = if previous { "prev_timeout=1ms new_timeout=0ms" } else { "adopted existing timeout=0ms" };
    FocusReport::enabled_at_start(change, protection(previous))
}

pub(crate) fn enabled(previous: bool) -> FocusReport {
    let change = format!("prev_timeout={}ms new_timeout=0ms", u8::from(previous));
    FocusReport::enabled(&change, protection(previous))
}

fn protection(previous: bool) -> &'static str {
    if previous {
        "Programs can no longer take the focus by themselves."
    } else {
        "Hyprland already keeps programs from taking the focus. Nothing had to be changed."
    }
}

/// `restored` is the value that the option has again.
pub(crate) fn disabled(restored: bool) -> FocusReport {
    let message = if restored {
        "Programs can take the focus by themselves again."
    } else {
        "Nothing had to be changed: Hyprland itself keeps programs from taking the focus."
    };
    FocusReport::disabled(&format!("prev_timeout=0ms restored={}ms", u8::from(restored)), message)
}

pub(crate) fn enable_at_start_failed(error: &FocusLockError) -> FocusReport {
    explained(FocusReport::enable_at_start_failed(error), error)
}

pub(crate) fn toggle_failed(error: &FocusLockError) -> FocusReport {
    explained(FocusReport::toggle_failed(error), error)
}

/// Whoever uses another compositor should read that in the popup already.
fn explained(report: FocusReport, error: &FocusLockError) -> FocusReport {
    let message = match error {
        FocusLockError::Unavailable(_) => {
            "Focus lock needs Hyprland, which does not answer. See activity.log for details."
        }
        FocusLockError::Refused(_) => return report,
    };
    let notification = report.notification.map(|popup| Notification { message: message.to_owned(), ..popup });
    FocusReport { notification, ..report }
}
