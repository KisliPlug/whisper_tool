//! The fakes. They note every call in the words of the recorded traces, and do what the script says.

use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clipboard::Clipboard;
use tool_core::clock::{LocalTime, WallClock};
use tool_core::cue::{Cue, CuePlayer};
use tool_core::notification::{Notification, Notifier};
use tool_core::screen::{
    EditorOutcome, EditorSession, PictureEditor, PreparedEditor, Rect, RegionBorder, RegionCapture,
    RegionGrabber, RegionPicker, RgbImage, ScreenError, Screenshot, ScreenshotSource, VisibleBorder,
};
use tool_core::stop_switch::StopSwitch;
use tool_screen::pictures::{PictureFiles, PngFiles};
use tool_screen::shot::ClipboardFiles;
use tool_screen::video::Recording;
use tool_screen::video::export::RecordingExporter;
use tool_screen::video::pacing::FrameRate;
use tool_screen::video::recorder::{ActiveRecording, Recorder};
use tool_screen::video::spool::SpoolWriter;

use crate::service::stage::Stage;

/// All ports at once.
pub(crate) struct Fake(pub(crate) Arc<Stage>);

impl ActivityLog for Fake {
    fn write(&self, severity: Severity, line: &str) {
        let level = match severity {
            Severity::Info => "INFO",
            Severity::Warning => "WARNING",
            Severity::Error => "ERROR",
            Severity::Critical => "CRITICAL",
        };
        self.0.note(json!(["log", level, line]));
    }
}

impl Notifier for Fake {
    fn show(&self, popup: Notification) {
        let Notification { title, message, succeeded, subject_label, subject, detail, .. } = popup;
        let popup = json!({
            "title": title,
            "message": message,
            "ok": succeeded,
            "subject_label": subject_label,
            "subject": subject,
            "detail": detail,
        });
        self.0.note(json!(["toast", popup]));
    }
}

impl Clipboard for Fake {
    fn set_text(&self, text: &str) -> io::Result<()> {
        self.0.note(json!(["clipboard_copy", text]));
        (self.0.script.copy)()
    }

    fn set_files(&self, files: &[PathBuf]) -> io::Result<()> {
        self.0.note(match self.0.script.clipboard_files {
            ClipboardFiles::All => json!(["clipboard_copy_files", files]),
            ClipboardFiles::FirstAsPicture => json!(["clipboard_copy_image", files[0]]),
        });
        (self.0.script.copy)()
    }
}

impl CuePlayer for Fake {
    fn play(&self, cue: Cue) {
        let name = match cue {
            Cue::VideoStart => "video_start",
            Cue::VideoStop => "video_stop",
            Cue::Shutter => "shutter",
            Cue::VoiceStart | Cue::VoiceStop | Cue::VoiceError => "a sound of the dictation",
        };
        self.0.note(json!(["sound", name]));
    }
}

impl WallClock for Fake {
    /// The time of all recorded traces.
    fn now(&self) -> LocalTime {
        LocalTime { year: 2026, month: 3, day: 4, hour: 5, minute: 6, second: 7, microsecond: 89_012 }
    }
}

impl ScreenshotSource for Fake {
    fn take(&self) -> Result<Option<Screenshot>, ScreenError> {
        (self.0.script.take)()
    }

    fn cancel(&self) {
        (self.0.script.cancel)();
    }
}

impl RegionPicker for Fake {
    fn pick(&self) -> Result<Option<Rect>, ScreenError> {
        self.0.note(json!(["select_region", "live", null]));
        (self.0.script.pick)()
    }

    fn cancel(&self) {
        (self.0.script.cancel)();
    }
}

/// A list of numbers, as in the recorded traces.
fn numbers(region: Rect) -> Value {
    json!([region.x, region.y, region.width, region.height])
}

fn shape(picture: &RgbImage) -> Value {
    json!([picture.height, picture.width, 3])
}

impl RegionCapture for Fake {
    fn open(&self, _: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError> {
        Ok(Box::new(FlickeringScreen { stage: Arc::clone(&self.0), count: 0 }))
    }
}

/// Every picture has another shade of gray.
struct FlickeringScreen {
    stage: Arc<Stage>,
    count: u8,
}

impl RegionGrabber for FlickeringScreen {
    fn grab(&mut self, rgb: &mut [u8]) -> Result<(), ScreenError> {
        self.stage.note(json!(["grab"]));
        self.count = self.count.wrapping_add(1);
        rgb.fill(self.count);
        Ok(())
    }
}

impl RegionBorder for Fake {
    fn show(&self, region: Rect) -> Result<Box<dyn VisibleBorder>, ScreenError> {
        self.0.note(json!(["make_border_indicator", numbers(region)]));
        self.0.note(json!(["border.show"]));
        (self.0.script.show_border)()?;
        Ok(Box::new(FakeBorder(Arc::clone(&self.0))))
    }
}

struct FakeBorder(Arc<Stage>);

impl VisibleBorder for FakeBorder {}

impl Drop for FakeBorder {
    fn drop(&mut self) {
        self.0.note(json!(["border.hide"]));
    }
}

impl Recorder for Fake {
    fn start(
        &self,
        region: Rect,
        rate: FrameRate,
        on_ended: Box<dyn FnOnce() + Send>,
    ) -> Result<Box<dyn ActiveRecording>, ScreenError> {
        self.0.note(json!(["make_video_recorder", numbers(region), rate.per_second() as u64]));
        self.0.note(json!(["recorder.start"]));
        self.0.ends_of_recordings.lock().expect("no panic with the lock").push(on_ended);
        Ok(Box::new(FakeRecording { stage: Arc::clone(&self.0), region, rate, is_finished: false }))
    }
}

struct FakeRecording {
    stage: Arc<Stage>,
    region: Rect,
    rate: FrameRate,
    is_finished: bool,
}

impl ActiveRecording for FakeRecording {
    fn finish(mut self: Box<Self>) -> Result<Recording, ScreenError> {
        self.is_finished = true;
        self.stage.note(json!(["recorder.stop"]));
        let (count, ended_early) = (self.stage.script.finish_recording)()?;
        let mut writer = SpoolWriter::new(1, 1, Box::new(Cursor::new(Vec::new()))).expect("a compressor");
        for _ in 0..count {
            writer.append(vec![0; 3]).expect("enough memory");
        }
        let frames = writer.finish().expect("a decompressor");
        Ok(Recording { region: self.region, rate: self.rate, frames, ended_early })
    }
}

impl Drop for FakeRecording {
    fn drop(&mut self) {
        if !self.is_finished {
            self.stage.note(json!(["recorder.discard"]));
        }
    }
}

/// One fake for every file of a recording.
pub(crate) fn exporters(stage: &Arc<Stage>) -> Vec<Box<dyn RecordingExporter>> {
    let exporter = |(file_name, label)| -> Box<dyn RecordingExporter> {
        Box::new(FakeExporter { stage: Arc::clone(stage), file_name, label })
    };
    [("recording.gif", "GIF"), ("recording.mp4", "MP4"), ("frames.png", "frame grid")].map(exporter).into()
}

struct FakeExporter {
    stage: Arc<Stage>,
    file_name: &'static str,
    label: &'static str,
}

impl RecordingExporter for FakeExporter {
    fn file_name(&self) -> &'static str {
        self.file_name
    }

    fn label(&self) -> &'static str {
        self.label
    }

    fn export(&self, recording: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError> {
        // The recorded traces have one entry for all files together.
        if self.label == "GIF" {
            let rate = recording.rate.per_second() as u64;
            let recording = json!({ "frames": recording.frames.count(), "fps": rate });
            self.stage.note(json!(["export_all", recording, target.parent()]));
        }
        (self.stage.script.export)(stop)
    }
}

impl PictureEditor for Fake {
    fn prepare(&self) -> Box<dyn PreparedEditor> {
        (self.0.script.prepare_editor)();
        Box::new(FakePreparedEditor { stage: Arc::clone(&self.0), has_picture: false })
    }

    fn close_all(&self) {
        (self.0.script.close_editors)();
    }
}

struct FakePreparedEditor {
    stage: Arc<Stage>,
    has_picture: bool,
}

impl PreparedEditor for FakePreparedEditor {
    fn open(mut self: Box<Self>, picture: Arc<RgbImage>) -> Result<Box<dyn EditorSession>, ScreenError> {
        self.has_picture = true;
        self.stage.note(json!(["start_annotation_session", shape(&picture)]));
        (self.stage.script.open_editor)()?;
        Ok(Box::new(FakeSession(Arc::clone(&self.stage))))
    }
}

impl Drop for FakePreparedEditor {
    fn drop(&mut self) {
        if !self.has_picture {
            (self.stage.script.end_unused_editor)();
        }
    }
}

struct FakeSession(Arc<Stage>);

impl EditorSession for FakeSession {
    fn wait(self: Box<Self>) -> Result<EditorOutcome, ScreenError> {
        self.0.note(json!(["wait_annotation_session"]));
        (self.0.script.edit)()
    }
}

impl PictureFiles for Fake {
    fn create(&self, path: &Path, picture: &RgbImage) -> io::Result<()> {
        let written = (self.0.script.save_picture)(path).and_then(|()| PngFiles.create(path, picture));
        let is_taken = written.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists);
        // The service tries another name then.
        if !is_taken {
            self.0.note(json!(["save_png", shape(picture), path]));
        }
        written
    }
}
