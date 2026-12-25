//! The folder in which one editor leaves its outcome.

use std::fs::{self, File};
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;
use tool_core::activity_log::ActivityLog;
use tool_os::error_text;

const PREFIX: &str = "whisper_annotator_";
/// Locked as long as this program uses the folder. The lock ends with the program, however it ends.
const LOCK: &str = "session.lock";

/// Removed when it is dropped. What cannot be removed at that moment goes at the next start of the program.
pub(crate) struct SessionFolder {
    // Dropped first: an open file could keep the folder from being removed.
    _lock: File,
    folder: TempDir,
}

impl SessionFolder {
    pub(crate) fn create(root: &Path) -> io::Result<Self> {
        let mut folder = tempfile::Builder::new();
        // Pictures may be private, and all users of the computer share the folder for temporary files.
        #[cfg(unix)]
        folder.permissions(fs::Permissions::from_mode(0o700));
        let folder = folder.prefix(PREFIX).rand_bytes(8).tempdir_in(root)?;
        let lock = create_lock(folder.path())?;
        Ok(Self { _lock: lock, folder })
    }

    pub(crate) fn path(&self) -> &Path {
        self.folder.path()
    }

    /// Whether the editor has written something. It does so only when the user has saved or cancelled.
    pub(crate) fn has_results(&self) -> bool {
        // A folder that cannot be read has no results either.
        let Ok(entries) = fs::read_dir(self.path()) else { return false };
        entries.flatten().any(|entry| entry.file_name() != LOCK)
    }
}

/// The file gets its real name only after it has been locked. Otherwise [`remove_abandoned`] could take a
/// new folder for an abandoned one.
fn create_lock(folder: &Path) -> io::Result<File> {
    let provisional = folder.join("session.new");
    let lock = File::create_new(&provisional)?;
    lock.lock()?;
    fs::rename(provisional, folder.join(LOCK))?;
    Ok(lock)
}

/// Removes the folders of a program that was killed before it could do that itself.
pub(crate) fn remove_abandoned(root: &Path, log: &dyn ActivityLog) {
    let failed = |path: &Path, error: &io::Error| {
        log.warning(&format!("SHOT_CLEANUP | {} not removed: {}", path.display(), error_text(error)));
    };
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => return failed(root, &error),
    };
    for folder in entries.flatten() {
        let is_session = folder.file_name().as_encoded_bytes().starts_with(PREFIX.as_bytes());
        let path = folder.path();
        if is_session
            && is_abandoned(&path)
            && let Err(error) = fs::remove_dir_all(&path)
        {
            failed(&path, &error);
        }
    }
}

/// A folder without our lock file was made by another program.
fn is_abandoned(session_folder: &Path) -> bool {
    File::open(session_folder.join(LOCK)).is_ok_and(|lock| lock.try_lock().is_ok())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tool_core::activity_log::Severity;

    use super::*;

    struct NoWarnings;

    impl ActivityLog for NoWarnings {
        fn write(&self, _: Severity, line: &str) {
            panic!("{line}");
        }
    }

    fn folder_with(root: &Path, name: &str, file: &str) -> PathBuf {
        let folder = root.join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(file), "").unwrap();
        folder
    }

    #[test]
    fn only_folders_of_dead_programs_are_removed() {
        let root = tempfile::tempdir().unwrap();
        let abandoned = folder_with(root.path(), "whisper_annotator_dead", LOCK);
        let foreign = folder_with(root.path(), "whisper_annotator_foreign", "picture.png");
        let other = folder_with(root.path(), "something", LOCK);
        let in_use = SessionFolder::create(root.path()).unwrap();

        remove_abandoned(root.path(), &NoWarnings);

        assert!(!abandoned.exists());
        assert!(foreign.exists() && other.exists());
        assert!(in_use.path().exists());
    }

    #[test]
    fn the_folder_goes_with_the_session() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionFolder::create(root.path()).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        drop(session);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_look_into_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionFolder::create(root.path()).unwrap();
        let mode = fs::metadata(session.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }

    #[test]
    fn files_of_the_editor_are_noticed() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionFolder::create(root.path()).unwrap();
        assert!(!session.has_results());
        fs::write(session.path().join("edited_0.png"), "").unwrap();
        assert!(session.has_results());
    }
}
