//! Runs a service between fakes, and remembers what they have seen.

use std::fs;
use std::io;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};
use tempfile::TempDir;
use tool_core::screen::{
    EditorOutcome, Rect, RgbImage, ScreenActivity, ScreenControl, ScreenError, Screenshot,
};
use tool_core::stop_switch::StopSwitch;
use tool_screen::shot::ClipboardFiles;
use tool_screen::video::recorder::Recorder;
use tool_screen::{Components, ScreenOptions, ScreenPorts, ScreenService, VideoPorts};

use crate::service::fakes::{Fake, exporters};

/// Only a test that hangs waits for so long.
pub(crate) const LIMIT: Duration = Duration::from_secs(60);
const POISONED: &str = "no panic with the lock";

/// What the user marks, unless a test says something else.
pub(crate) const REGION: Rect = Rect { x: -1900, y: 40, width: 641, height: 481 };

/// One function of a port.
pub(crate) type Answer<T> = Box<dyn Fn() -> Result<T, ScreenError> + Send + Sync>;
/// Makes one file of a recording. The switch ends that early.
type Export = Box<dyn Fn(&StopSwitch) -> Result<(), ScreenError> + Send + Sync>;
type SavePicture = Box<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

/// What the fakes do. By default everything works at once.
pub(crate) struct Script {
    pub(crate) take: Answer<Option<Screenshot>>,
    pub(crate) pick: Answer<Option<Rect>>,
    /// Cancels both pickers.
    pub(crate) cancel: Box<dyn Fn() + Send + Sync>,
    pub(crate) show_border: Answer<()>,
    /// The number of frames, and why the recording has ended early.
    pub(crate) finish_recording: Answer<(usize, Option<ScreenError>)>,
    pub(crate) export: Export,
    pub(crate) prepare_editor: Box<dyn Fn() + Send + Sync>,
    /// For an editor that was prepared and never gets a picture.
    pub(crate) end_unused_editor: Box<dyn Fn() + Send + Sync>,
    pub(crate) open_editor: Answer<()>,
    pub(crate) edit: Answer<EditorOutcome>,
    pub(crate) close_editors: Box<dyn Fn() + Send + Sync>,
    /// Is asked before a picture is written.
    pub(crate) save_picture: SavePicture,
    pub(crate) copy: Box<dyn Fn() -> io::Result<()> + Send + Sync>,
    pub(crate) clipboard_files: ClipboardFiles,
    pub(crate) frame_rate: f64,
    pub(crate) has_video: bool,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            take: Box::new(|| Ok(Some(screenshot(REGION)))),
            pick: Box::new(|| Ok(Some(REGION))),
            cancel: Box::new(|| {}),
            show_border: Box::new(|| Ok(())),
            finish_recording: Box::new(|| Ok((30, None))),
            export: Box::new(|_| Ok(())),
            prepare_editor: Box::new(|| {}),
            end_unused_editor: Box::new(|| {}),
            open_editor: Box::new(|| Ok(())),
            edit: Box::new(|| Ok(EditorOutcome::Project { image: picture(4, 3), annotations: b"{}".into() })),
            close_editors: Box::new(|| {}),
            save_picture: Box::new(|_| Ok(())),
            copy: Box::new(|| Ok(())),
            clipboard_files: ClipboardFiles::All,
            frame_rate: 15.0,
            has_video: true,
        }
    }
}

pub(crate) fn picture(width: u32, height: u32) -> RgbImage {
    RgbImage { width, height, pixels: vec![0; (width * height * 3) as usize] }
}

pub(crate) fn screenshot(region: Rect) -> Screenshot {
    Screenshot { image: picture(region.width, region.height), region }
}

/// The surroundings of one service.
pub(crate) struct Stage {
    pub(crate) script: Script,
    folder: TempDir,
    entries: Mutex<Vec<Value>>,
    changed: Condvar,
    /// What a recording calls when it ends by itself, for all recordings so far.
    pub(crate) ends_of_recordings: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Stage {
    pub(crate) fn new(script: Script) -> Arc<Self> {
        Arc::new(Self {
            script,
            folder: tempfile::tempdir().expect("a temporary folder"),
            entries: Mutex::default(),
            changed: Condvar::new(),
            ends_of_recordings: Mutex::default(),
        })
    }

    /// The service has to create it.
    pub(crate) fn output(&self) -> PathBuf {
        // `TEMP` can have slashes of both kinds, but the service writes all paths in the usual form.
        self.folder.path().join("records").components().collect()
    }

    pub(crate) fn options(&self) -> ScreenOptions {
        ScreenOptions { output_folder: self.output(), frame_rate: self.script.frame_rate, ffmpeg: None }
    }

    pub(crate) fn ports(self: &Arc<Self>) -> ScreenPorts {
        let fake = || Arc::new(Fake(Arc::clone(self)));
        let video = || VideoPorts { picker: fake(), capture: fake(), border: fake() };
        ScreenPorts {
            log: fake(),
            notifier: fake(),
            clipboard: fake(),
            cues: fake(),
            clock: fake(),
            screenshots: fake(),
            editor: fake(),
            video: self.script.has_video.then(video),
        }
    }

    pub(crate) fn start(self: &Arc<Self>) -> ScreenService {
        let recorder = || -> Box<dyn Recorder> { Box::new(Fake(Arc::clone(self))) };
        let components = Components {
            recorder: self.script.has_video.then(recorder),
            exporters: exporters(self),
            pictures: Box::new(Fake(Arc::clone(self))),
            clipboard_files: self.script.clipboard_files,
        };
        ScreenService::start_with(self.options(), self.ports(), components).expect("a worker")
    }

    pub(crate) fn note(&self, entry: Value) {
        let output = self.output();
        let entry = normalized(entry, &output.to_string_lossy());
        self.lock().push(entry);
        self.changed.notify_all();
    }

    /// Everything that has happened, in this order.
    pub(crate) fn entries(&self) -> Vec<Value> {
        self.lock().clone()
    }

    pub(crate) fn wait_until(&self, is_enough: impl Fn(&[Value]) -> bool) {
        let is_missing = |entries: &mut Vec<Value>| !is_enough(entries);
        let waited = self.changed.wait_timeout_while(self.lock(), LIMIT, is_missing);
        let (entries, result) = waited.expect(POISONED);
        assert!(!result.timed_out(), "this is all that has happened: {entries:#?}");
    }

    pub(crate) fn wait_for_lines(&self, tag: &str, count: usize) {
        self.wait_until(|entries| lines(entries, tag).len() >= count);
    }

    /// Returns the first popup with this title as soon as it has been shown.
    pub(crate) fn wait_for_popup(&self, title: &str) -> Value {
        self.wait_until(|entries| popup(entries, title).is_some());
        popup(&self.entries(), title).expect("popups are never forgotten")
    }

    /// The lines of the log that begin with a tag.
    pub(crate) fn lines(&self, tag: &str) -> Vec<String> {
        lines(&self.entries(), tag)
    }

    /// How often something with this name has happened.
    pub(crate) fn count(&self, name: &str) -> usize {
        self.entries().iter().filter(|entry| entry[0] == name).count()
    }

    /// The saved files with the names of their folders, and the folders.
    pub(crate) fn saved(&self) -> (Vec<String>, Vec<String>) {
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        let output = self.output();
        for name in names_in(&output) {
            if output.join(&name).is_dir() {
                files.extend(names_in(&output.join(&name)).iter().map(|file| format!("{name}/{file}")));
                folders.push(name);
            } else {
                files.push(name);
            }
        }
        files.sort();
        folders.sort();
        (files, folders)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Value>> {
        self.entries.lock().expect(POISONED)
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        // Nothing has been saved.
        return Vec::new();
    };
    entries.map(|entry| entry.expect("a file").file_name().to_string_lossy().into_owned()).collect()
}

fn lines(entries: &[Value], tag: &str) -> Vec<String> {
    let lines = entries.iter().filter(|entry| entry[0] == "log").filter_map(|entry| entry[2].as_str());
    lines.filter(|line| line.starts_with(tag)).map(str::to_owned).collect()
}

fn popup(entries: &[Value], title: &str) -> Option<Value> {
    entries.iter().map(|entry| &entry[1]).find(|popup| popup["title"] == title).cloned()
}

/// Replaces what is different in every run: the output folder becomes `<OUT>`, and all durations `# ms`.
/// Paths get the separators of Windows.
pub(crate) fn normalized(entry: Value, output: &str) -> Value {
    static DURATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+ ms").expect("a valid pattern"));
    match entry {
        Value::String(text) => {
            let text = text.replace(output, "<OUT>").replace(MAIN_SEPARATOR, "\\");
            json!(DURATION.replace_all(&text, "# ms"))
        }
        Value::Array(items) => items.into_iter().map(|item| normalized(item, output)).collect(),
        Value::Object(fields) => {
            fields.into_iter().map(|(name, value)| (name, normalized(value, output))).collect()
        }
        other => other,
    }
}

/// Waits for an activity that the fakes do not notice.
pub(crate) fn wait_for_activity(service: &ScreenService, is_right: impl Fn(ScreenActivity) -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !is_right(service.activity()) {
        assert!(Instant::now() < deadline, "{:?}", service.activity());
        thread::sleep(Duration::from_millis(1));
    }
}

/// Holds everybody back who wants to pass, until it is opened.
#[derive(Clone, Default)]
pub(crate) struct Gate(Arc<(Mutex<Passage>, Condvar)>);

#[derive(Default)]
struct Passage {
    is_open: bool,
    visitors: usize,
}

impl Gate {
    pub(crate) fn pass(&self) {
        self.change(|passage| passage.visitors += 1);
        self.wait(|passage| passage.is_open);
    }

    pub(crate) fn open(&self) {
        self.change(|passage| passage.is_open = true);
    }

    pub(crate) fn wait_for_visitors(&self, count: usize) {
        self.wait(|passage| passage.visitors >= count);
    }

    fn change(&self, change: impl FnOnce(&mut Passage)) {
        let (passage, changed) = &*self.0;
        change(&mut passage.lock().expect(POISONED));
        changed.notify_all();
    }

    fn wait(&self, is_right: impl Fn(&Passage) -> bool) {
        let (passage, changed) = &*self.0;
        let guard = passage.lock().expect(POISONED);
        let waited = changed.wait_timeout_while(guard, LIMIT, |passage| !is_right(passage));
        let has_timed_out = waited.expect(POISONED).1.timed_out();
        assert!(!has_timed_out, "nobody has come to the gate, or nobody has opened it");
    }
}
