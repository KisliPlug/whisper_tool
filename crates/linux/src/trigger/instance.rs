//! One program per socket, and a file at its path that belongs to this program.

use std::fs::{self, File, TryLockError};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use thiserror::Error;
use tool_os::error_text;

use super::connection::connect;
use super::socket_path::{SocketEnvironment, socket_path};

/// The address of a socket has room for 108 bytes, one of them for the end mark.
const LONGEST_PATH: usize = 107;

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("another whisper-tool is already running (socket {0})")]
    AlreadyRunning(PathBuf),
    #[error("cannot open the trigger socket {0}: a file of another kind has this name")]
    NotASocket(PathBuf),
    #[error("the path of the trigger socket is longer than {limit} bytes: {0}", limit = LONGEST_PATH)]
    PathTooLong(PathBuf),
    #[error("cannot open the trigger socket {path}: {}", error_text(.error))]
    Failed { path: PathBuf, error: io::Error },
}

/// Says that this is the only program for its socket. The system takes it back when the program ends,
/// however that happens.
pub struct InstanceLock {
    path: PathBuf,
    _file: File,
}

impl InstanceLock {
    /// Call it at the start of the program, before anything that a second one must not do.
    pub fn acquire() -> Result<Self, ServerError> {
        Self::acquire_for(socket_path(&SocketEnvironment::current()))
    }

    /// The same for a socket at another place.
    pub fn acquire_for(path: PathBuf) -> Result<Self, ServerError> {
        if path.as_os_str().len() > LONGEST_PATH {
            return Err(ServerError::PathTooLong(path));
        }
        let failed = |error| ServerError::Failed { path: path.clone(), error };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        // The lock file stays for good. If it were removed, two programs could lock two different files.
        let mut lock_path = path.clone().into_os_string();
        lock_path.push(".lock");
        let file = File::options().write(true).create(true).truncate(false).mode(0o600).open(lock_path);
        let file = file.map_err(failed)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(ServerError::AlreadyRunning(path)),
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        }
        make_room(&path)?;
        Ok(Self { path, _file: file })
    }

    pub fn socket_path(&self) -> &Path {
        &self.path
    }
}

/// Removes a socket that a crashed program has left behind.
///
/// The first version of the program takes no lock, so the socket itself has to tell whether it is alive.
pub(super) fn make_room(path: &Path) -> Result<(), ServerError> {
    let failed = |error| ServerError::Failed { path: path.to_owned(), error };
    let file_type = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(failed(error)),
    };
    if !file_type.is_socket() {
        return Err(ServerError::NotASocket(path.to_owned()));
    }
    match connect(path) {
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            fs::remove_file(path).map_err(failed)
        }
        // Somebody is there, but has no time.
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            Err(ServerError::AlreadyRunning(path.to_owned()))
        }
        Err(error) => Err(failed(error)),
        Ok(_) => Err(ServerError::AlreadyRunning(path.to_owned())),
    }
}

/// The file of our socket. It is removed with this value, but only while it is still ours: another
/// program may have put its own socket there.
pub(super) struct SocketFile {
    path: PathBuf,
    identity: (u64, u64),
}

impl SocketFile {
    /// Takes over the file that has just been created at the path.
    pub(super) fn claim(path: &Path) -> io::Result<Self> {
        Ok(Self { path: path.to_owned(), identity: identity(path)? })
    }
}

impl Drop for SocketFile {
    fn drop(&mut self) {
        if identity(&self.path).is_ok_and(|identity| identity == self.identity) {
            // If it stays, the next start finds out that nobody listens to it.
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Device and number of a file. They stay with the file, the path does not.
fn identity(path: &Path) -> io::Result<(u64, u64)> {
    let metadata = fs::symlink_metadata(path)?;
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    fn socket_in(folder: &tempfile::TempDir) -> PathBuf {
        folder.path().join("new/whisper.sock")
    }

    #[test]
    fn a_second_program_is_refused_until_the_first_one_ends() {
        let folder = tempfile::tempdir().unwrap();
        let path = socket_in(&folder);
        let first = InstanceLock::acquire_for(path.clone()).unwrap();
        let refused = InstanceLock::acquire_for(path.clone());
        assert!(matches!(refused, Err(ServerError::AlreadyRunning(_))));
        drop(first);
        assert!(InstanceLock::acquire_for(path).is_ok());
    }

    #[test]
    fn a_program_without_a_lock_is_recognized_by_its_socket() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("whisper.sock");
        let old_program = UnixListener::bind(&path).unwrap();
        let refused = InstanceLock::acquire_for(path.clone());
        assert!(matches!(refused, Err(ServerError::AlreadyRunning(_))));
        assert!(path.exists());
        // The file stays, as after a crash.
        drop(old_program);
        assert!(InstanceLock::acquire_for(path.clone()).is_ok());
        assert!(!path.exists());
    }

    #[test]
    fn a_file_that_is_no_socket_is_never_removed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("whisper.sock");
        fs::write(&path, "important").unwrap();
        assert!(matches!(InstanceLock::acquire_for(path.clone()), Err(ServerError::NotASocket(_))));
        assert_eq!(fs::read_to_string(path).unwrap(), "important");
    }

    #[test]
    fn a_path_without_room_in_the_address_is_explained() {
        let path = PathBuf::from("/tmp").join("a".repeat(LONGEST_PATH));
        let error = InstanceLock::acquire_for(path).map(|_| ()).unwrap_err();
        assert!(error.to_string().starts_with("the path of the trigger socket is longer than 107 bytes: "));
    }

    #[test]
    fn only_the_own_file_is_removed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("whisper.sock");
        fs::write(&path, "ours").unwrap();
        drop(SocketFile::claim(&path).unwrap());
        assert!(!path.exists());

        fs::write(&path, "ours").unwrap();
        let ours = SocketFile::claim(&path).unwrap();
        // The new file exists before the old one goes, so they cannot get the same number.
        let foreign = folder.path().join("foreign");
        fs::write(&foreign, "foreign").unwrap();
        fs::rename(&foreign, &path).unwrap();
        drop(ours);
        assert_eq!(fs::read_to_string(path).unwrap(), "foreign");
    }
}
