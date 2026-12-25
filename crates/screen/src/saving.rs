//! Saves screenshots, copies them and tells the user about it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tool_core::cue::Cue;
use tool_core::mutex::lock;
use tool_core::screen::{Delivery, NotePicture, Rect, RgbImage, SCREENSHOT_FILE};
use tool_os::error_text;

use crate::messages;
use crate::naming::batch_stems;
use crate::pictures::PictureFiles;
use crate::shared::Shared;
use crate::shot::{ClipboardFiles, SaveFailure, SavedKind, SavedShot, ShotMode, path_text};
use crate::store::write_new_file;

pub(crate) enum ShotContent<'a> {
    Plain(&'a RgbImage),
    /// `annotations` is the text of the JSON file.
    Project {
        image: &'a RgbImage,
        annotations: &'a [u8],
    },
    Pictures {
        notes: &'a [NotePicture],
        delivery: Delivery,
    },
}

pub(crate) struct ShotSaver {
    shared: Arc<Shared>,
    pictures: Box<dyn PictureFiles>,
    clipboard_files: ClipboardFiles,
    /// The worker and every open editor can save. One after the other, the last picture is also the one
    /// that is in the clipboard at the end.
    turn: Mutex<()>,
}

impl ShotSaver {
    pub(crate) fn new(
        shared: Arc<Shared>,
        pictures: Box<dyn PictureFiles>,
        clipboard_files: ClipboardFiles,
    ) -> Self {
        Self { shared, pictures, clipboard_files, turn: Mutex::new(()) }
    }

    /// `region` is where the picture was taken.
    pub(crate) fn save(&self, mode: ShotMode, region: Rect, content: &ShotContent<'_>) {
        let popup = match self.store(mode, region, content) {
            Ok(shot) => messages::shot_saved(&shot, self.clipboard_files),
            Err(failure) => messages::shot_not_saved(&failure, self.shared.store.folder()),
        };
        self.shared.notifier.show(popup);
    }

    /// The editor has failed. The picture that it was opened with is not lost.
    pub(crate) fn save_without_notes(&self, picture: &RgbImage, region: Rect, problem: &str) {
        let rescued = self.store(ShotMode::Edit, region, &ShotContent::Plain(picture));
        self.shared.notifier.show(messages::editor_failed(problem, &rescued));
    }

    fn store(
        &self,
        mode: ShotMode,
        region: Rect,
        content: &ShotContent<'_>,
    ) -> Result<SavedShot, SaveFailure> {
        // The lock protects no data, so it does not matter when somebody has panicked with it.
        let turn = lock(&self.turn);
        let started = Instant::now();
        let written = self.write(content);
        let encoding = started.elapsed();
        let mut shot = written.inspect_err(|failure| {
            self.shared.log.error(&format!("SHOT_ERROR   | save failed: {}", failure.reason));
        })?;
        self.shared.cues.play(Cue::Shutter);
        let started = Instant::now();
        shot.clipboard_error = self.copy(&shot).err().map(|error| error_text(&error));
        let copying = started.elapsed();
        drop(turn);
        self.shared.log.info(&format!(
            "SHOT_SAVED   | mode={} region={}x{} files={} encode={:.0} ms clip={:.0} ms primary={}{}",
            mode.name(),
            region.width,
            region.height,
            shot.pictures.len(),
            encoding.as_secs_f64() * 1000.0,
            copying.as_secs_f64() * 1000.0,
            shot.first_path(),
            shot.clipboard_note(self.clipboard_files),
        ));
        Ok(shot)
    }

    fn write(&self, content: &ShotContent<'_>) -> Result<SavedShot, SaveFailure> {
        match content {
            ShotContent::Plain(picture) => self.write_plain(picture),
            ShotContent::Project { image, annotations } => self.write_project(image, annotations),
            ShotContent::Pictures { notes, delivery } => self.write_series(notes, *delivery),
        }
    }

    fn write_plain(&self, picture: &RgbImage) -> Result<SavedShot, SaveFailure> {
        let (_, path) = self.write_in_new_folder("screenshot_", picture).map_err(|error| failure(&error))?;
        Ok(saved(SavedKind::Plain, vec![path]))
    }

    fn write_project(&self, picture: &RgbImage, annotations: &[u8]) -> Result<SavedShot, SaveFailure> {
        let (folder, path) =
            self.write_in_new_folder("screenshot_edited_", picture).map_err(|error| failure(&error))?;
        let written =
            write_new_file(&folder.join("annotations.json"), |file| io::Write::write_all(file, annotations));
        match written {
            Ok(()) => Ok(saved(SavedKind::Project { folder }, vec![path])),
            Err(error) => Err(SaveFailure { pictures: vec![path], ..failure(&error) }),
        }
    }

    /// Returns the folder and the picture in it.
    fn write_in_new_folder(&self, prefix: &str, picture: &RgbImage) -> io::Result<(PathBuf, PathBuf)> {
        let store = &self.shared.store;
        let folder = store.create_folder(prefix, store.now())?;
        let path = folder.join(SCREENSHOT_FILE);
        let written = self.pictures.create(&path, picture);
        if written.is_err() {
            // An empty folder would look like a saved screenshot. The error that is reported is the one
            // that has prevented the picture.
            let _ = fs::remove_dir(&folder);
        }
        written.map(|()| (folder, path))
    }

    /// All pictures get the same time, so that they stand together in the folder.
    fn write_series(&self, notes: &[NotePicture], delivery: Delivery) -> Result<SavedShot, SaveFailure> {
        let names: Vec<_> = notes.iter().map(|note| note.note_name.as_deref()).collect();
        let store = &self.shared.store;
        let time = store.now();
        let mut pictures = Vec::new();
        for (stem, note) in batch_stems(&names).iter().zip(notes) {
            let create = |path: &Path| self.pictures.create(path, &note.image);
            match store.create_png(stem, time, create) {
                Ok(path) => pictures.push(path),
                Err(error) => return Err(SaveFailure { pictures, ..failure(&error) }),
            }
        }
        Ok(saved(SavedKind::Pictures(delivery), pictures))
    }

    fn copy(&self, shot: &SavedShot) -> io::Result<()> {
        let clipboard = &self.shared.clipboard;
        match &shot.kind {
            SavedKind::Pictures(Delivery::Files) => clipboard.set_files(&shot.pictures),
            SavedKind::Project { folder } => clipboard.set_text(&path_text(folder)),
            SavedKind::Plain | SavedKind::Pictures(Delivery::PathOfFirst) => {
                clipboard.set_text(&shot.first_path())
            }
        }
    }
}

fn saved(kind: SavedKind, pictures: Vec<PathBuf>) -> SavedShot {
    SavedShot { kind, pictures, clipboard_error: None }
}

fn failure(error: &io::Error) -> SaveFailure {
    SaveFailure { reason: error_text(error), pictures: Vec::new() }
}
