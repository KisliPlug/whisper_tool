use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use png::ColorType;
use serde_json::json;
use tool_core::screen::ScreenError;
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::Case;
use tool_screen::video::Recording;
use tool_screen::video::export::{ExportResult, RecordingExporter, export_all, standard_exporters};

use crate::video::support::{cases, gray, noise, recording};

const SIZE: (u32, u32) = (33, 21);

fn small_recording() -> Recording {
    recording(SIZE, [gray(SIZE, 1), noise(SIZE, 1), gray(SIZE, 2)])
}

/// Begins a file and then does what the test wants.
struct FakeExporter<Finish> {
    file_name: &'static str,
    attempts: Arc<Mutex<Vec<&'static str>>>,
    finish: Finish,
}

impl<Finish> RecordingExporter for FakeExporter<Finish>
where
    Finish: Fn(&StopSwitch) -> Result<(), ScreenError> + Send + Sync,
{
    fn file_name(&self) -> &'static str {
        self.file_name
    }

    fn label(&self) -> &'static str {
        "file"
    }

    fn export(&self, _: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError> {
        self.attempts.lock().expect("no panic with the lock").push(self.file_name);
        fs::write(target, "half of the file").expect("a writable folder");
        (self.finish)(stop)
    }
}

fn fake_exporters(
    attempts: &Arc<Mutex<Vec<&'static str>>>,
    finish: impl Fn(&'static str, &StopSwitch) -> Result<(), ScreenError> + Clone + Send + Sync + 'static,
) -> Vec<Box<dyn RecordingExporter>> {
    let exporter = |file_name: &'static str| -> Box<dyn RecordingExporter> {
        let finish = finish.clone();
        let finish = move |stop: &StopSwitch| finish(file_name, stop);
        Box::new(FakeExporter { file_name, attempts: Arc::clone(attempts), finish })
    };
    ["recording.gif", "recording.mp4", "frames.png"].map(exporter).into()
}

fn files_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("a folder");
    let mut names: Vec<_> =
        entries.map(|entry| entry.expect("a file").file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_failure_does_not_touch_the_other_files() {
    for Case { index, input, output } in cases("export_all_isolation") {
        let failing = input["failing_formats"].clone();
        let attempts = Arc::default();
        let exporters = fake_exporters(&attempts, move |file_name, _| {
            let fails = failing.as_array().is_some_and(|names| names.contains(&json!(file_name)));
            if fails { Err(ScreenError::new("disk full")) } else { Ok(()) }
        });
        let folder = tempfile::tempdir().unwrap();
        let stop = StopSwitch::new();
        let results = export_all(&exporters, &mut small_recording(), folder.path(), &stop).unwrap();
        assert_eq!(json!(*attempts.lock().unwrap()), output["attempted_in_order"], "case {index}");
        let failed: Vec<_> =
            results.iter().filter(|file| file.error.is_some()).map(|file| file.file_name).collect();
        assert_eq!(json!(failed), input["failing_formats"], "case {index}");
        for ExportResult { file_name, error, .. } in results {
            assert_eq!(folder.path().join(file_name).exists(), error.is_none(), "case {index}: {file_name}");
        }
    }
}

#[test]
fn a_panic_counts_as_a_failure() {
    let exporters = fake_exporters(&Arc::default(), |file_name, _| {
        assert_ne!(file_name, "recording.gif", "this panic belongs to the test");
        Ok(())
    });
    let folder = tempfile::tempdir().unwrap();
    let results = export_all(&exporters, &mut small_recording(), folder.path(), &StopSwitch::new()).unwrap();
    let reason = results[0].error.as_ref().unwrap().to_string();
    assert!(reason.contains("this panic belongs to the test"), "{reason}");
    assert_eq!(files_in(folder.path()), ["frames.png", "recording.mp4"]);
}

#[test]
fn a_stop_deletes_the_unfinished_file_and_makes_no_more() {
    let attempts = Arc::default();
    let exporters = fake_exporters(&attempts, |file_name, stop| {
        if file_name == "recording.mp4" {
            stop.stop();
            return Err(ScreenError::new("stopped"));
        }
        Ok(())
    });
    let folder = tempfile::tempdir().unwrap();
    let results = export_all(&exporters, &mut small_recording(), folder.path(), &StopSwitch::new());
    assert_eq!(results, None);
    assert_eq!(*attempts.lock().unwrap(), ["recording.gif", "recording.mp4"]);
    assert_eq!(files_in(folder.path()), ["recording.gif"]);
}

#[test]
fn without_ffmpeg_only_the_video_file_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    let exporters = standard_exporters(None);
    let results = export_all(&exporters, &mut small_recording(), folder.path(), &StopSwitch::new()).unwrap();
    let expected = [("GIF", None), ("MP4", Some("ffmpeg was not found")), ("frame grid", None)];
    let expected = expected.map(|(label, error)| (label, error.map(ScreenError::new)));
    let actual: Vec<_> = results.into_iter().map(|file| (file.label, file.error)).collect();
    assert_eq!(actual, expected);
    assert_eq!(files_in(folder.path()), ["frames.png", "recording.gif"]);

    let grid = fs::File::open(folder.path().join("frames.png")).unwrap();
    let grid = png::Decoder::new(std::io::BufReader::new(grid)).read_info().unwrap();
    assert_eq!((grid.info().width, grid.info().height), (SIZE.0 * 4, SIZE.1 * 3));
    assert_eq!((grid.info().color_type, grid.info().interlaced), (ColorType::Rgb, false));
}

/// This test program does not understand the arguments, writes that to its error output and fails.
#[test]
fn a_failing_ffmpeg_is_reported_with_its_own_words() {
    let folder = tempfile::tempdir().unwrap();
    let exporters = standard_exporters(std::env::current_exe().ok());
    let results = export_all(&exporters, &mut small_recording(), folder.path(), &StopSwitch::new()).unwrap();
    let reason = results[1].error.as_ref().unwrap().to_string();
    assert!(reason.starts_with("ffmpeg ended with "), "{reason}");
    assert!(reason.contains("option"), "{reason}");
    assert_eq!(files_in(folder.path()), ["frames.png", "recording.gif"]);
}

#[test]
fn an_ffmpeg_that_cannot_be_started_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    let exporters = standard_exporters(Some(folder.path().join("ffmpeg.exe")));
    let results = export_all(&exporters, &mut small_recording(), folder.path(), &StopSwitch::new()).unwrap();
    let reason = results[1].error.as_ref().unwrap().to_string();
    assert!(reason.starts_with("ffmpeg did not start: "), "{reason}");
}

#[test]
#[ignore = "needs ffmpeg in PATH"]
fn ffmpeg_makes_a_video() {
    let ffmpeg = tool_os::command::find_program("ffmpeg").expect("ffmpeg in PATH");
    let size = (641, 481);
    let frames = (0..30).map(|number| gray(size, number * 8));
    let folder = tempfile::tempdir().unwrap();
    let exporters = standard_exporters(Some(ffmpeg));
    let results =
        export_all(&exporters, &mut recording(size, frames), folder.path(), &StopSwitch::new()).unwrap();
    assert!(results.iter().all(|file| file.error.is_none()), "{results:?}");
    let video = fs::read(folder.path().join("recording.mp4")).unwrap();
    assert_eq!(&video[4..8], b"ftyp");
}
