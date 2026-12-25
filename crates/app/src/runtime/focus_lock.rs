//! The focus lock from the start of the program to its end.

use std::sync::Mutex;

use tool_core::focus_guard::{FocusGuard, FocusReport};
use tool_core::mutex::lock;

use crate::console::Color;
use crate::dictation::Feedback;

pub(super) struct FocusLock {
    /// `None` after the end: a key press that comes late must not change the setting of the user again.
    guard: Mutex<Option<Box<dyn FocusGuard>>>,
    feedback: Feedback,
}

impl FocusLock {
    pub(super) fn new(guard: Box<dyn FocusGuard>, feedback: &Feedback) -> Self {
        Self { guard: Mutex::new(Some(guard)), feedback: feedback.clone() }
    }

    pub(super) fn enable(&self) {
        self.change(|guard| guard.enable());
    }

    pub(super) fn toggle(&self) {
        self.change(|guard| guard.toggle());
    }

    /// Puts the setting of the user back, for good.
    pub(super) fn restore(&self) {
        let guard = lock(&self.guard).take();
        if let Some(report) = guard.and_then(|guard| guard.restore()) {
            self.tell(report);
        }
    }

    fn change(&self, change: impl FnOnce(&dyn FocusGuard) -> FocusReport) {
        // Held until the popup is on its way, so that two quick changes are reported in the right order.
        let guard = lock(&self.guard);
        if let Some(guard) = guard.as_deref() {
            self.tell(change(guard));
        }
    }

    fn tell(&self, report: FocusReport) {
        let Feedback { log, console, notifier, .. } = &self.feedback;
        log.write(report.severity, &report.log_line);
        let is_disabled = report.is_disabled();
        let Some(popup) = report.notification else { return };
        let color = match popup.succeeded {
            false => Color::Red,
            true if is_disabled => Color::Yellow,
            true => Color::Green,
        };
        console.print(color, &popup.title);
        notifier.show(popup);
    }
}
