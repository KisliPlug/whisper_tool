//! Turns a recording into files.

use std::fs;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use tool_core::screen::ScreenError;
use tool_core::stop_switch::StopSwitch;

use super::Recording;
use super::gif::GifExporter;
use super::grid::GridExporter;
use super::mp4::Mp4Exporter;
use crate::panics::panic_error;

/// Makes one of the files.
pub trait RecordingExporter: Send + Sync {
    fn file_name(&self) -> &'static str;

    /// What messages call the file.
    fn label(&self) -> &'static str;

    /// Creates the file `target`. Returns early with an error when the switch is stopped.
    fn export(&self, recording: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError>;
}

/// GIF, MP4 and frame grid.
pub fn standard_exporters(ffmpeg: Option<PathBuf>) -> Vec<Box<dyn RecordingExporter>> {
    vec![Box::new(GifExporter), Box::new(Mp4Exporter::new(ffmpeg)), Box::new(GridExporter)]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportResult {
    pub file_name: &'static str,
    pub label: &'static str,
    pub error: Option<ScreenError>,
}

/// Makes all files one after the other. A failure of one does not touch the others, and leaves no
/// half-finished file behind.
///
/// `None` means that the switch was stopped before everything was done. Finished files stay.
pub fn export_all(
    exporters: &[Box<dyn RecordingExporter>],
    recording: &mut Recording,
    folder: &Path,
    stop: &StopSwitch,
) -> Option<Vec<ExportResult>> {
    let mut results = Vec::new();
    for exporter in exporters {
        let target = folder.join(exporter.file_name());
        // A panic may leave the reader of the frames in a strange state, but it checks every frame.
        let export = AssertUnwindSafe(|| exporter.export(recording, &target, stop));
        let error = catch_unwind(export).unwrap_or_else(|panic| Err(panic_error(panic.as_ref()))).err();
        if error.is_some() {
            discard(&target);
            if stop.is_stopped() {
                return None;
            }
        }
        results.push(ExportResult { file_name: exporter.file_name(), label: exporter.label(), error });
    }
    Some(results)
}

/// Often there is no file, because the export has failed before creating it. Nothing better can be done
/// about a file that cannot be deleted than to report the failed export.
fn discard(target: &Path) {
    let _ = fs::remove_file(target);
}

/// The error of an export that notices the stop.
pub(super) fn check_stop(stop: &StopSwitch) -> io::Result<()> {
    if stop.is_stopped() {
        return Err(io::Error::new(ErrorKind::Interrupted, "the export was stopped"));
    }
    Ok(())
}
