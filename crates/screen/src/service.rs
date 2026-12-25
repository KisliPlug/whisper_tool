//! The way in: starts the worker, takes the keys, and ends everything at the end of the program.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use tool_core::activity_log::ActivityLog;
use tool_core::clipboard::Clipboard;
use tool_core::clock::WallClock;
use tool_core::cue::CuePlayer;
use tool_core::notification::Notifier;
use tool_core::screen::{
    ExportsAtExit, PictureEditor, RegionBorder, RegionCapture, RegionPicker, ScreenActivity, ScreenCommand,
    ScreenControl, ScreenError, ScreenshotSource,
};

use crate::editing::Editing;
use crate::messages;
use crate::orders::Order;
use crate::pictures::{PictureFiles, PngFiles};
use crate::recordings::{Recordings, VideoTools};
use crate::saving::ShotSaver;
use crate::shared::Shared;
use crate::shot::ClipboardFiles;
use crate::store::Store;
use crate::video::export::{RecordingExporter, standard_exporters};
use crate::video::pacing::FrameRate;
use crate::video::recorder::{Recorder, ScreenRecorder};
use crate::worker::Worker;

/// How long the worker and the editors may take at the end of the program. They may be just writing their
/// last file.
const STOP_LIMIT: Duration = Duration::from_secs(2);
/// How long an export that was given up may take to delete its file.
const CLEANUP_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq)]
pub struct ScreenOptions {
    /// Everything is saved in it. It is created when it is needed.
    pub output_folder: PathBuf,
    /// Frames per second of a recording.
    pub frame_rate: f64,
    /// `None` when there is no such program. Recordings are saved without a video file then.
    pub ffmpeg: Option<PathBuf>,
}

pub struct ScreenPorts {
    pub log: Arc<dyn ActivityLog>,
    pub notifier: Arc<dyn Notifier>,
    pub clipboard: Arc<dyn Clipboard>,
    pub cues: Arc<dyn CuePlayer>,
    pub clock: Arc<dyn WallClock>,
    pub screenshots: Arc<dyn ScreenshotSource>,
    pub editor: Arc<dyn PictureEditor>,
    /// `None` where the screen cannot be recorded. The key for it then shows a popup that says so.
    pub video: Option<VideoPorts>,
}

pub struct VideoPorts {
    pub picker: Arc<dyn RegionPicker>,
    pub capture: Arc<dyn RegionCapture>,
    pub border: Arc<dyn RegionBorder>,
}

/// The parts that record and write files. Tests replace them with recorded ones.
pub struct Components {
    /// `None` where the screen cannot be recorded.
    pub recorder: Option<Box<dyn Recorder>>,
    pub exporters: Vec<Box<dyn RecordingExporter>>,
    pub pictures: Box<dyn PictureFiles>,
    pub clipboard_files: ClipboardFiles,
}

impl Components {
    pub fn standard(options: &ScreenOptions, ports: &ScreenPorts) -> Self {
        let recorder = |video: &VideoPorts| -> Box<dyn Recorder> {
            Box::new(ScreenRecorder::new(Arc::clone(&video.capture), options.output_folder.clone()))
        };
        Self {
            recorder: ports.video.as_ref().map(recorder),
            exporters: standard_exporters(options.ffmpeg.clone()),
            pictures: Box::new(PngFiles),
            clipboard_files: ClipboardFiles::of_this_system(),
        }
    }
}

/// Takes screenshots and records videos on its own threads.
pub struct ScreenService {
    shared: Arc<Shared>,
    orders: Sender<Order>,
    screenshots: Arc<dyn ScreenshotSource>,
    picker: Option<Arc<dyn RegionPicker>>,
    editor: Arc<dyn PictureEditor>,
}

impl ScreenService {
    pub fn start(options: ScreenOptions, ports: ScreenPorts) -> Result<Self, ScreenError> {
        let components = Components::standard(&options, &ports);
        Self::start_with(options, ports, components)
    }

    pub fn start_with(
        options: ScreenOptions,
        ports: ScreenPorts,
        components: Components,
    ) -> Result<Self, ScreenError> {
        let ScreenOptions { output_folder, frame_rate, ffmpeg: _ } = options;
        let ScreenPorts { log, notifier, clipboard, cues, clock, screenshots, editor, video } = ports;
        let Components { recorder, exporters, pictures, clipboard_files } = components;
        let rate = frame_rate_or_default(frame_rate, log.as_ref());
        let store = Store::new(&output_folder, clock);
        let shared = Arc::new(Shared { log, notifier, clipboard, cues, store, status: Arc::default() });
        let saver = Arc::new(ShotSaver::new(Arc::clone(&shared), pictures, clipboard_files));
        let picker = video.as_ref().map(|video| Arc::clone(&video.picker));
        let tools = video.zip(recorder).map(|(video, recorder)| VideoTools {
            picker: video.picker,
            border: video.border,
            recorder,
            rate,
            exporters: exporters.into(),
        });
        let (orders, receiver) = mpsc::channel();
        let worker = Worker {
            shared: Arc::clone(&shared),
            screenshots: Arc::clone(&screenshots),
            saver: Arc::clone(&saver),
            editing: Editing { shared: Arc::clone(&shared), editor: Arc::clone(&editor), saver },
            recordings: tools.map(|tools| Recordings::new(Arc::clone(&shared), tools, orders.clone())),
        };
        worker.start(receiver)?;
        Ok(Self { shared, orders, screenshots, picker, editor })
    }

    /// Closes pickers until the worker has ended. Once is not enough: the worker may be just about to
    /// open one.
    fn end_worker(&self) {
        const PAUSE: Duration = Duration::from_millis(50);
        let status = &self.shared.status;
        let mut deadline = Instant::now() + STOP_LIMIT;
        while Instant::now() < deadline {
            self.screenshots.cancel();
            if let Some(picker) = &self.picker {
                picker.cancel();
            }
            if status.wait_for_worker(Instant::now() + PAUSE) {
                return;
            }
            if status.has_wanted_recording() {
                // Its last frames may still be on the way to a slow disk.
                deadline = Instant::now() + STOP_LIMIT;
            }
        }
        self.warn("the worker has not ended in time");
    }

    /// Exports that are not given up may take as long as they need.
    fn end_exports(&self) {
        let Shared { status, notifier, .. } = &*self.shared;
        if !status.abandoned().is_stopped() && status.activity().exporting {
            notifier.show(messages::exit_waits_for_export());
            status.wait_for_exports_or_abandon();
        }
        if !status.wait_for_exports(Instant::now() + CLEANUP_LIMIT) {
            self.warn("an export has not ended in time");
        }
    }

    fn warn(&self, problem: &str) {
        self.shared.log.warning(&format!("SCREEN_STOP  | {problem}"));
    }
}

fn frame_rate_or_default(per_second: f64, log: &dyn ActivityLog) -> FrameRate {
    FrameRate::new(per_second).unwrap_or_else(|| {
        let default = FrameRate::DEFAULT;
        log.warning(&format!(
            "VIDEO_WARN   | screen.video_fps={per_second} cannot be used, using {}",
            default.per_second()
        ));
        default
    })
}

impl ScreenControl for ScreenService {
    fn send(&self, command: ScreenCommand) {
        let key = match command {
            ScreenCommand::ToggleVideo => "video hotkey pressed",
            ScreenCommand::TakeScreenshot => "screenshot hotkey pressed (plain)",
            ScreenCommand::EditScreenshot => "screenshot-edit hotkey pressed",
        };
        self.shared.log.info(&format!("KEY          | {key}"));
        self.shared.status.press(command, |order| {
            // The worker ends only after the stop, and then no key gets this far.
            let _ = self.orders.send(order);
        });
    }

    fn activity(&self) -> ScreenActivity {
        self.shared.status.activity()
    }

    fn stop(&self, exports: ExportsAtExit) {
        let status = &self.shared.status;
        let deadline = Instant::now() + STOP_LIMIT;
        if exports == ExportsAtExit::Abandon {
            status.abandon_recordings();
        }
        status.begin_stop();
        // Nobody listens any more when this is the second stop.
        let _ = self.orders.send(Order::Shutdown);
        self.editor.close_all();
        self.end_worker();
        // The worker may have opened one more editor before it ended.
        self.editor.close_all();
        if !status.wait_for_editors(deadline) {
            self.warn("an editor has not ended in time");
        }
        self.end_exports();
    }
}

impl Drop for ScreenService {
    /// Threads would go on without the service. Whoever wants to keep a recording has called `stop`.
    fn drop(&mut self) {
        if !self.shared.status.is_stopping() {
            self.stop(ExportsAtExit::Abandon);
        }
    }
}
