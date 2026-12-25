//! A file that stops growing while there is still room on the disk.

use std::env;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use super::spool::SpoolFile;

/// For the files that are made of a short recording, and for all other programs.
const SMALLEST_RESERVE: u64 = 2 << 30;

/// Refuses to grow when there would be no room left for the files that are made of its content.
pub struct LimitedFile<File> {
    file: File,
    /// How many bytes are free on the fullest disk. `None` when nobody can tell.
    free_space: Box<dyn Fn() -> Option<u64> + Send>,
    size: u64,
}

impl<File: SpoolFile> LimitedFile<File> {
    /// `file` is empty. Fails when the disk is too full for a beginning.
    pub fn new(file: File, free_space: impl Fn() -> Option<u64> + Send + 'static) -> io::Result<Self> {
        let limited = Self { file, free_space: Box::new(free_space), size: 0 };
        limited.check_space()?;
        Ok(limited)
    }

    fn check_space(&self) -> io::Result<()> {
        // A GIF has a third of the bytes of the raw frames, and noise is all that no compression makes smaller.
        let reserve = SMALLEST_RESERVE.max(self.size / 2);
        match (self.free_space)() {
            Some(free) if free < reserve => {
                Err(io::Error::new(ErrorKind::StorageFull, "the disk is almost full"))
            }
            _ => Ok(()),
        }
    }
}

impl<File: SpoolFile> Write for LimitedFile<File> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check_space()?;
        let count = self.file.write(bytes)?;
        self.size += count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl<File: SpoolFile> Read for LimitedFile<File> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl<File: SpoolFile> Seek for LimitedFile<File> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

/// A file that disappears together with this program. What is made of it will be saved in `output_folder`.
pub(super) fn temporary_file(output_folder: &Path) -> io::Result<Box<dyn SpoolFile>> {
    let temporary_folder = env::temp_dir();
    let free_space = smaller_space(move || free_space_for(&temporary_folder), free_space_for(output_folder));
    Ok(Box::new(LimitedFile::new(tempfile::tempfile()?, free_space)?))
}

/// The disk of the output folder is asked only once, at the beginning. A recording needs no room there until it ends,
/// and a slow network drive would hold it up with every frame.
fn smaller_space(temporary: impl Fn() -> Option<u64>, output: Option<u64>) -> impl Fn() -> Option<u64> {
    move || temporary().into_iter().chain(output).min()
}

/// The folder does not have to exist yet.
fn free_space_for(folder: &Path) -> Option<u64> {
    folder.ancestors().find_map(free_space)
}

#[cfg(windows)]
fn free_space(folder: &Path) -> Option<u64> {
    use std::ptr;
    use tool_os::windows::wide;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut free = 0;
    // SAFETY: the name ends with a zero, and the call writes one number of this type to the address.
    let is_known = unsafe {
        GetDiskFreeSpaceExW(wide(folder).as_ptr(), &raw mut free, ptr::null_mut(), ptr::null_mut()) != 0
    };
    is_known.then_some(free)
}

/// Recording exists only on Windows so far.
#[cfg(not(windows))]
fn free_space(_folder: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    const ENOUGH: u64 = 100 << 30;

    type FileInMemory = LimitedFile<Cursor<Vec<u8>>>;

    /// A file on a disk whose free space the test decides.
    fn file_on_disk(space: u64) -> (io::Result<FileInMemory>, Arc<AtomicU64>) {
        let space = Arc::new(AtomicU64::new(space));
        let disk = Arc::clone(&space);
        let file = LimitedFile::new(Cursor::new(Vec::new()), move || Some(disk.load(Ordering::Relaxed)));
        (file, space)
    }

    #[test]
    fn a_file_grows_while_there_is_room() {
        let (file, space) = file_on_disk(SMALLEST_RESERVE);
        let mut file = file.unwrap();
        file.write_all(b"frames").unwrap();
        space.store(SMALLEST_RESERVE - 1, Ordering::Relaxed);
        let error = file.write_all(b"more").unwrap_err();
        assert_eq!(
            (error.kind(), error.to_string().as_str()),
            (ErrorKind::StorageFull, "the disk is almost full")
        );
        // What is in the file can still be read.
        let mut content = Vec::new();
        file.seek(SeekFrom::Start(0)).unwrap();
        file.read_to_end(&mut content).unwrap();
        assert_eq!(content, b"frames");
    }

    #[test]
    fn a_big_file_needs_a_bigger_reserve() {
        let (file, space) = file_on_disk(ENOUGH);
        let mut file = file.unwrap();
        file.size = 10 << 30;
        file.write_all(b"frames").unwrap();
        space.store(5 << 30, Ordering::Relaxed);
        assert!(file.write_all(b"frames").is_err());
    }

    #[test]
    fn nothing_begins_on_a_full_disk() {
        assert!(file_on_disk(SMALLEST_RESERVE - 1).0.is_err());
    }

    #[test]
    fn without_an_answer_the_file_has_no_limit() {
        let mut file = LimitedFile::new(Cursor::new(Vec::new()), || None).unwrap();
        file.write_all(b"frames").unwrap();
    }

    #[test]
    fn the_fuller_disk_decides() {
        let space = |temporary, output| smaller_space(move || temporary, output)();
        assert_eq!(space(Some(1), Some(2)), Some(1));
        assert_eq!(space(Some(2), Some(1)), Some(1));
        assert_eq!(space(Some(1), None), Some(1));
        assert_eq!(space(None, Some(1)), Some(1));
        assert_eq!(space(None, None), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_folder_may_be_missing() {
        let folder = tempfile::tempdir().unwrap();
        assert!(free_space_for(&folder.path().join("missing").join("folder")).unwrap() > 0);
        assert_eq!(free_space_for(Path::new("")), None);
    }
}
