//! What the worker and the threads of editors and exports use together.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::clipboard::Clipboard;
use tool_core::cue::CuePlayer;
use tool_core::notification::Notifier;
use tool_core::screen::ScreenError;

use crate::messages;
use crate::orders::Order;
use crate::panics::panic_error;
use crate::status::Status;
use crate::store::Store;

pub(crate) struct Shared {
    pub(crate) log: Arc<dyn ActivityLog>,
    pub(crate) notifier: Arc<dyn Notifier>,
    pub(crate) clipboard: Arc<dyn Clipboard>,
    pub(crate) cues: Arc<dyn CuePlayer>,
    pub(crate) store: Store,
    pub(crate) status: Arc<Status>,
}

impl Shared {
    /// Does the work for an order. The user learns about every failure, even about a panic, and the
    /// thread can go on.
    pub(crate) fn carry_out(&self, order: Order, work: impl FnOnce() -> Result<(), ScreenError>) {
        // A panic can leave nothing half changed that is used later: marks are taken back on the way.
        let result =
            catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| Err(panic_error(panic.as_ref())));
        if let Err(error) = result {
            self.report(order, &error);
        }
    }

    fn report(&self, order: Order, error: &ScreenError) {
        match order {
            Order::TakeScreenshot(mode) | Order::RefuseScreenshot(mode) => {
                let mode_name = mode.name();
                self.log.error(&format!("SHOT_ERROR   | handler for ev=shot_{mode_name} failed: {error}"));
                let reason = format!("The screenshot could not be taken: {error}");
                self.notifier.show(messages::shot_failed(mode, &reason));
            }
            Order::StartRecording => self.report_recording("Could not start recording", error),
            Order::FinishRecording | Order::RecordingEnded(_) => {
                self.report_recording("Could not finish recording", error);
            }
            Order::Shutdown => self.log.error(&format!("VIDEO_ERROR  | shutdown cleanup failed: {error}")),
        }
    }

    fn report_recording(&self, problem: &str, error: &ScreenError) {
        self.log.error(&format!("VIDEO_ERROR  | handler for ev=video failed: {error}"));
        self.notifier.show(messages::recording_failed(&format!("{problem}: {error}")));
    }
}
