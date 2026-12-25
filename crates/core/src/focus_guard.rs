//! Protection against programs that jump into the foreground.

use std::fmt::Display;

use crate::activity_log::Severity;
use crate::notification::Notification;

const ENABLED: &str = "Focus Lock Enabled";
const DISABLED: &str = "Focus Lock Disabled";

/// What has changed, in the words of the log and of the popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusReport {
    pub severity: Severity,
    pub log_line: String,
    pub notification: Option<Notification>,
}

/// `change` is what the log says about the setting of the system, `message` is what the user reads.
impl FocusReport {
    pub fn enabled_at_start(change: &str, message: impl Into<String>) -> Self {
        let popup = Notification::success(ENABLED, message).with_detail("Auto-enabled on startup.");
        Self::success(format!("FOCUS_LOCK   | AUTO | {change}"), popup)
    }

    pub fn enabled(change: &str, message: impl Into<String>) -> Self {
        Self::success(format!("FOCUS_LOCK   | ON  | {change}"), Notification::success(ENABLED, message))
    }

    pub fn disabled(change: &str, message: impl Into<String>) -> Self {
        let popup = Notification::success(DISABLED, message);
        Self::success(format!("FOCUS_LOCK   | OFF | {change}"), popup)
    }

    pub fn restored_at_exit() -> Self {
        let log_line = "FOCUS_LOCK   | auto-restored on exit".to_owned();
        Self { severity: Severity::Info, log_line, notification: None }
    }

    pub fn enable_at_start_failed(error: impl Display) -> Self {
        let message = "Could not auto-enable focus lock. See activity.log for details.";
        Self::failure(format!("FOCUS_ERROR  | auto-enable failed: {error}"), message)
    }

    pub fn toggle_failed(error: impl Display) -> Self {
        let message = "Could not toggle focus lock. See activity.log for details.";
        Self::failure(format!("FOCUS_ERROR  | toggle failed: {error}"), message)
    }

    pub fn restore_failed(error: impl Display) -> Self {
        let log_line = format!("EXIT_ERROR   | focus_lock.restore_if_locked failed: {error}");
        Self { severity: Severity::Error, log_line, notification: None }
    }

    /// Whether the protection has just been switched off.
    pub fn is_disabled(&self) -> bool {
        self.notification.as_ref().is_some_and(|popup| popup.title == DISABLED)
    }

    fn success(log_line: String, popup: Notification) -> Self {
        Self { severity: Severity::Info, log_line, notification: Some(with_subject(popup)) }
    }

    fn failure(log_line: String, message: &str) -> Self {
        let popup = Notification::failure("Focus Lock Failed", message);
        Self { severity: Severity::Error, log_line, notification: Some(with_subject(popup)) }
    }
}

fn with_subject(popup: Notification) -> Notification {
    popup.with_subject("Feature", "focus-lock")
}

pub trait FocusGuard: Send + Sync {
    /// Switches the protection on at the start of the program.
    fn enable(&self) -> FocusReport;

    /// Switches it on or off when the user asks for it.
    fn toggle(&self) -> FocusReport;

    /// Puts the setting of the user back. `None` when nothing of ours is left to undo.
    fn restore(&self) -> Option<FocusReport>;
}
