//! New files and folders below the output folder. Existing ones are never replaced.

use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tool_core::clock::{LocalTime, WallClock};

/// The highest number that a taken name gets. After that the time stamp becomes more precise.
const LAST_NUMBER: u32 = 999;

pub struct Store {
    folder: PathBuf,
    clock: Arc<dyn WallClock>,
}

impl Store {
    /// The folder is created when something is saved in it.
    pub fn new(folder: &Path, clock: Arc<dyn WallClock>) -> Self {
        // Collecting the parts gives all of them the same separator.
        Self { folder: folder.components().collect(), clock }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn now(&self) -> LocalTime {
        self.clock.now()
    }

    /// Creates a folder whose name is the prefix and the time.
    pub fn create_folder(&self, prefix: &str, time: LocalTime) -> io::Result<PathBuf> {
        self.create(time, |stamp| {
            let path = self.folder.join(format!("{prefix}{stamp}"));
            fs::create_dir(&path).map(|()| path)
        })
    }

    /// Creates a PNG file whose name is the stem and the time.
    ///
    /// `write` has to fail with [`ErrorKind::AlreadyExists`] when there is such a file.
    pub fn create_png(
        &self,
        stem: &str,
        time: LocalTime,
        write: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        self.create(time, |stamp| {
            let path = self.folder.join(format!("{stem}_{stamp}.png"));
            write(&path).map(|()| path)
        })
    }

    /// Tries one name after the other. Creating is the test whether a name is free, so nothing can take
    /// it in between.
    fn create(&self, time: LocalTime, create: impl Fn(&str) -> io::Result<PathBuf>) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.folder)?;
        let stamp = time.file_stamp();
        for number in 1..=LAST_NUMBER {
            let numbered = if number == 1 { stamp.clone() } else { format!("{stamp}_{number}") };
            match create(&numbered) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                result => return result,
            }
        }
        create(&self.clock.now().precise_file_stamp())
    }
}

/// Creates a file that must not exist yet. When writing fails, nothing of it stays.
pub fn write_new_file(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    let mut output = BufWriter::new(File::create_new(path)?);
    let written = write(&mut output).and_then(|()| output.flush());
    drop(output);
    if written.is_err() {
        // The reason why it was not written says more than a failure to clean up.
        let _ = fs::remove_file(path);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_file_disappears() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        let error = write_new_file(&path, |output| {
            output.write_all(&[0; 100_000])?;
            Err(io::Error::other("disk full"))
        });
        assert_eq!(error.unwrap_err().to_string(), "disk full");
        assert!(!path.exists());
    }

    #[test]
    fn an_existing_file_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        fs::write(&path, "old").unwrap();
        let error = write_new_file(&path, |output| output.write_all(b"new")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    }
}
