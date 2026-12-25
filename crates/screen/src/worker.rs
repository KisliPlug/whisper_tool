//! The thread that carries out the orders, one after the other.

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;

use tool_core::screen::{PreparedEditor, ScreenError, Screenshot, ScreenshotSource};
use tool_os::screen_error;

use crate::editing::Editing;
use crate::messages;
use crate::orders::Order;
use crate::recordings::Recordings;
use crate::saving::{ShotContent, ShotSaver};
use crate::shared::Shared;
use crate::shot::ShotMode;

pub(crate) struct Worker {
    pub(crate) shared: Arc<Shared>,
    pub(crate) screenshots: Arc<dyn ScreenshotSource>,
    pub(crate) saver: Arc<ShotSaver>,
    pub(crate) editing: Editing,
    /// `None` where the screen cannot be recorded.
    pub(crate) recordings: Option<Recordings>,
}

impl Worker {
    pub(crate) fn start(self, orders: Receiver<Order>) -> Result<(), ScreenError> {
        let working = self.shared.status.working();
        let work = move || {
            let _working = working;
            self.run(&orders);
        };
        let thread = thread::Builder::new().name("screen-worker".to_owned()).spawn(work);
        thread.map(drop).map_err(|error| screen_error(&error))
    }

    fn run(mut self, orders: &Receiver<Order>) {
        for order in orders {
            let shared = Arc::clone(&self.shared);
            shared.carry_out(order, || self.obey(order));
            if order == Order::Shutdown {
                return;
            }
        }
    }

    fn obey(&mut self, order: Order) -> Result<(), ScreenError> {
        match (order, &mut self.recordings) {
            (Order::TakeScreenshot(mode), _) => self.take_screenshot(mode),
            (Order::RefuseScreenshot(_), _) => self.refuse_screenshot(),
            (Order::StartRecording, None) => self.refuse_recording(),
            (Order::StartRecording, Some(recordings)) => return recordings.start(),
            (Order::FinishRecording, Some(recordings)) => return recordings.finish(),
            (Order::RecordingEnded(number), Some(recordings)) => return recordings.finish_ended(number),
            (Order::Shutdown, Some(recordings)) => return recordings.shut_down(),
            // Without recordings there is nothing to end.
            (Order::FinishRecording | Order::RecordingEnded(_) | Order::Shutdown, None) => {}
        }
        Ok(())
    }

    fn refuse_recording(&self) {
        const REASON: &str = "Screen recording is only available on Windows.";
        // The key counts as an open picker until the order for it is done.
        let _picking = self.shared.status.picking();
        self.shared.log.error(&format!("VIDEO_ERROR  | {REASON}"));
        self.shared.notifier.show(messages::recording_failed(REASON));
    }

    fn refuse_screenshot(&self) {
        self.shared.log.info("SHOT_IGNORED | video recording in progress");
        self.shared.notifier.show(messages::shot_refused());
    }

    fn take_screenshot(&self, mode: ShotMode) {
        let Shared { log, status, .. } = &*self.shared;
        let picking = status.picking();
        if status.is_stopping() {
            return;
        }
        let mode_name = mode.name();
        log.info(&format!("SHOT_START   | mode={mode_name}, capturing frozen snapshot for region select"));
        // It starts while the user marks the region. Without a picture it ends unseen.
        let editor = (mode == ShotMode::Edit).then(|| self.editing.prepare());
        let taken = self.screenshots.take();
        // The picker is closed. While the picture is being saved, the next one can be ordered.
        drop(picking);
        match taken {
            Ok(Some(shot)) if shot.image.width == 0 || shot.image.height == 0 => {
                self.report(mode, "empty region after crop", "The selected region was empty after cropping.");
            }
            Ok(Some(shot)) => self.use_screenshot(shot, editor),
            Ok(None) => log.info(&format!("SHOT_CANCEL  | selection aborted (mode={mode_name})")),
            Err(error) => {
                let reason = format!("Could not capture the screen: {error}");
                self.report(mode, &format!("capture failed: {error}"), &reason);
            }
        }
    }

    fn use_screenshot(&self, shot: Screenshot, editor: Option<Box<dyn PreparedEditor>>) {
        match editor {
            Some(editor) => self.editing.open(editor, shot),
            None => self.saver.save(ShotMode::Plain, shot.region, &ShotContent::Plain(&shot.image)),
        }
    }

    fn report(&self, mode: ShotMode, entry: &str, reason: &str) {
        self.shared.log.error(&format!("SHOT_ERROR   | {entry}"));
        self.shared.notifier.show(messages::shot_failed(mode, reason));
    }
}
