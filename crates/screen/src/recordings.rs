//! Records videos of a region and has them exported.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;

use tool_core::cue::Cue;
use tool_core::screen::{RegionBorder, RegionPicker, ScreenError, VisibleBorder};
use tool_os::{error_text, screen_error};

use crate::messages::{self, ExportedRecording};
use crate::orders::Order;
use crate::shared::Shared;
use crate::shot::{clipboard_error_note, path_text};
use crate::status::Mark;
use crate::video::export::{ExportResult, RecordingExporter, export_all};
use crate::video::pacing::FrameRate;
use crate::video::recorder::{ActiveRecording, Recorder};
use crate::video::{Recording, lower_thread_priority};

pub(crate) struct VideoTools {
    pub(crate) picker: Arc<dyn RegionPicker>,
    pub(crate) border: Arc<dyn RegionBorder>,
    pub(crate) recorder: Box<dyn Recorder>,
    pub(crate) rate: FrameRate,
    pub(crate) exporters: Arc<[Box<dyn RecordingExporter>]>,
}

pub(crate) struct Recordings {
    shared: Arc<Shared>,
    tools: VideoTools,
    /// Tells the worker about a recording that ends by itself.
    orders: Sender<Order>,
    current: Option<CurrentRecording>,
    /// How many recordings there have been. This is also the number of the current one.
    count: u32,
}

/// The fields are dropped in this order when nobody finishes the recording.
struct CurrentRecording {
    active: Box<dyn ActiveRecording>,
    border: Box<dyn VisibleBorder>,
    mark: Mark,
}

impl Recordings {
    pub(crate) const fn new(shared: Arc<Shared>, tools: VideoTools, orders: Sender<Order>) -> Self {
        Self { shared, tools, orders, current: None, count: 0 }
    }

    /// Returns when the user has marked a region and the recording is running.
    pub(crate) fn start(&mut self) -> Result<(), ScreenError> {
        let Shared { log, cues, status, .. } = &*self.shared;
        let VideoTools { picker, border, recorder, rate, .. } = &self.tools;
        let picking = status.picking();
        if status.is_stopping() {
            return Ok(());
        }
        let Some(region) = picker.pick()? else {
            log.info("VIDEO_CANCEL | selection aborted");
            return Ok(());
        };
        self.count += 1;
        let (orders, number) = (self.orders.clone(), self.count);
        let on_ended = move || {
            // Without a worker there is nobody who could finish the recording.
            let _ = orders.send(Order::RecordingEnded(number));
        };
        let active = recorder.start(region, *rate, Box::new(on_ended))?;
        let border = border.show(region)?;
        // From the first sound on the key has to end the recording.
        let mark = status.recording();
        drop(picking);
        cues.play(Cue::VideoStart);
        let (width, height, x, y) = (region.width, region.height, region.x, region.y);
        log.info(&format!("VIDEO_START  | region={width}x{height} at ({x},{y})"));
        self.current = Some(CurrentRecording { active, border, mark });
        Ok(())
    }

    /// Finishes the recording with this number, unless a key has already done that.
    pub(crate) fn finish_ended(&mut self, number: u32) -> Result<(), ScreenError> {
        if number == self.count { self.finish() } else { Ok(()) }
    }

    /// Ends the recording and lets another thread save it. Does nothing when there is none, because it
    /// may have ended by itself just before the key was pressed.
    pub(crate) fn finish(&mut self) -> Result<(), ScreenError> {
        let Some(CurrentRecording { active, border, mark }) = self.current.take() else {
            return Ok(());
        };
        self.shared.status.finish_recording();
        let finished = active.finish();
        // The sound comes after the last frame and the border disappears after it, so neither of them can
        // be in the video.
        self.shared.cues.play(Cue::VideoStop);
        drop(border);
        let recording = finished?;
        if let Some(reason) = &recording.ended_early {
            self.shared.log.error(&format!("VIDEO_ERROR  | recording ended early: {reason}"));
        }
        if recording.frames.count() == 0 {
            self.shared.log.warning("VIDEO_EMPTY  | no frames captured");
            self.shared.notifier.show(messages::recording_empty(recording.ended_early.as_ref()));
            return Ok(());
        }
        let exporting = self.shared.status.exporting();
        drop(mark);
        self.export(recording, exporting)
    }

    /// The end of the program: a running recording is saved or, if the user has said so, discarded.
    pub(crate) fn shut_down(&mut self) -> Result<(), ScreenError> {
        if self.current.is_some() && self.shared.status.abandoned().is_stopped() {
            self.current = None;
            self.shared.log.info("VIDEO_CANCEL | recording discarded at exit");
        }
        self.finish()
    }

    fn export(&self, recording: Recording, exporting: Mark) -> Result<(), ScreenError> {
        let Shared { log, notifier, clipboard, store, .. } = &*self.shared;
        let folder = match store.create_folder("", store.now()) {
            Ok(folder) => folder,
            Err(error) => {
                let reason = error_text(&error);
                log.error(&format!("VIDEO_ERROR  | export failed: {reason}"));
                notifier.show(messages::recording_not_exported(&reason, store.folder()));
                return Ok(());
            }
        };
        // Now and not after the export, which can take minutes: the clipboard may have something newer
        // in it by then.
        let copied = clipboard.set_text(&path_text(&folder));
        let clipboard_error = copied.err().map(|error| error_text(&error));
        let shared = Arc::clone(&self.shared);
        let export = Export { shared: Arc::clone(&shared), recording, folder, clipboard_error };
        let exporters = Arc::clone(&self.tools.exporters);
        let work = move || {
            // Until the last message about it has been shown.
            let _exporting = exporting;
            lower_thread_priority();
            shared.carry_out(Order::FinishRecording, || {
                export.run(&exporters);
                Ok(())
            });
        };
        let exporter = thread::Builder::new().name("screen-export".to_owned()).spawn(work);
        exporter.map(drop).map_err(|error| screen_error(&error))
    }
}

/// A recording that is being saved.
struct Export {
    shared: Arc<Shared>,
    recording: Recording,
    folder: PathBuf,
    clipboard_error: Option<String>,
}

impl Export {
    fn run(mut self, exporters: &[Box<dyn RecordingExporter>]) {
        let abandoned = self.shared.status.abandoned();
        match export_all(exporters, &mut self.recording, &self.folder, abandoned) {
            Some(files) => self.report(&files),
            None => self.abandon(),
        }
    }

    fn report(&self, files: &[ExportResult]) {
        let Shared { log, notifier, .. } = &*self.shared;
        for file in files {
            if let Some(error) = &file.error {
                log.error(&format!("VIDEO_ERROR  | export failed: {}: {error}", file.file_name));
            }
        }
        let Recording { region, frames, ended_early, .. } = &self.recording;
        log.info(&format!(
            "VIDEO_END    | frames={} duration={:.2}s region={}x{} path={}{}",
            frames.count(),
            self.recording.seconds(),
            region.width,
            region.height,
            path_text(&self.folder),
            self.clipboard_error.as_deref().map(clipboard_error_note).unwrap_or_default(),
        ));
        notifier.show(messages::recording_exported(&ExportedRecording {
            folder: &self.folder,
            files,
            ended_early: ended_early.as_ref(),
            clipboard_error: self.clipboard_error.as_deref(),
        }));
    }

    fn abandon(&self) {
        // This fails when some files are already complete. They stay.
        let _ = fs::remove_dir(&self.folder);
        self.shared.log.info(&format!("VIDEO_CANCEL | export abandoned path={}", path_text(&self.folder)));
    }
}
