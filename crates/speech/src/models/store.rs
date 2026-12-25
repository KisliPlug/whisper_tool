//! The folder with the model files.

use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tool_core::speech::{EngineEvent, EngineListener, StartFailure};
use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;

use super::catalog::{PublishedFile, hexadecimal};

/// The way to the network. The store checks what arrives.
pub trait ModelSource: Send + Sync {
    /// Writes the file to `output`. Returns when it is complete, cannot be fetched or the switch has been
    /// used. `on_progress` takes the bytes so far and the bytes in all.
    fn download(
        &self,
        address: &str,
        output: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64, u64),
        stop: &StopSwitch,
    ) -> Result<(), String>;
}

/// The model files on the disk. A missing one is downloaded.
pub struct ModelStore {
    folder: PathBuf,
    source: Arc<dyn ModelSource>,
}

impl ModelStore {
    pub fn new(folder: PathBuf, source: Arc<dyn ModelSource>) -> Self {
        Self { folder, source }
    }

    /// The path of a file that is there and has the right size.
    ///
    /// The content has been checked after the download. Reading it all again would delay every start. See
    /// [`Self::check_content`].
    pub(crate) fn find(&self, file: &PublishedFile) -> Option<PathBuf> {
        let path = self.folder.join(&file.name);
        let is_whole = fs::metadata(&path).is_ok_and(|found| found.is_file() && found.len() == file.bytes);
        is_whole.then_some(path)
    }

    /// The path of the file. When it is missing, it is downloaded first.
    pub(crate) fn fetch(
        &self,
        file: &PublishedFile,
        stop: &StopSwitch,
        listener: &EngineListener,
    ) -> Result<PathBuf, StartFailure> {
        if let Some(path) = self.find(file) {
            return Ok(path);
        }
        let path = self.folder.join(&file.name);
        let partial = self.partial(file);
        let result = self
            .download(file, stop, listener)
            .and_then(|()| rename(&partial, &path, stop).map_err(|error| error_text(&error)));
        let Err(reason) = result else {
            return Ok(path);
        };
        // The next start downloads the whole file again, so the rest is of no use. It may not even exist.
        let _ = fs::remove_file(&partial);
        if stop.is_stopped() {
            return Err(StartFailure::Stopped);
        }
        Err(StartFailure::Failed(format!(
            "{} cannot be downloaded ({reason}). It can be copied by hand from {} to {}",
            file.name,
            file.address,
            self.folder.display()
        )))
    }

    /// Where a file grows. It gets its own name when it is complete.
    fn partial(&self, file: &PublishedFile) -> PathBuf {
        self.folder.join(format!("{}.part", file.name))
    }

    fn download(
        &self,
        file: &PublishedFile,
        stop: &StopSwitch,
        listener: &EngineListener,
    ) -> Result<(), String> {
        let target = fs::create_dir_all(&self.folder).and_then(|()| File::create(self.partial(file)));
        let target = target.map_err(|error| error_text(&error))?;
        let mut output = CheckedOutput::new(target, file, stop);
        let mut progress = Progress { file, listener, next: Some(0) };
        progress.report(0);
        self.source.download(&file.address, &mut output, &mut |done, _| progress.report(done), stop)?;
        // Later starts trust the size. Without this it could be right after a power failure and the
        // content still be missing.
        output.finish()?.sync_all().map_err(|error| error_text(&error))
    }

    /// Reads the whole file again, which takes seconds. A damaged one is deleted, so that the next start
    /// downloads it. The error is for the user. After a stop nobody is told anything.
    pub(crate) fn check_content(&self, file: &PublishedFile, stop: &StopSwitch) -> Result<(), String> {
        let path = self.folder.join(&file.name);
        let mut content = CheckedOutput::new(io::sink(), file, stop);
        let source = File::open(&path).map(|source| BufReader::with_capacity(1 << 20, source));
        let result = source.and_then(|mut source| io::copy(&mut source, &mut content));
        match result {
            _ if stop.is_stopped() => Ok(()),
            Err(error) => Err(format!("{} cannot be read: {}", path.display(), error_text(&error))),
            Ok(_) => content.finish().map(drop).map_err(|_| self.discard(file)),
        }
    }

    /// Deletes a damaged file. Returns what the user has to know about it.
    pub(crate) fn discard(&self, file: &PublishedFile) -> String {
        let path = self.folder.join(&file.name);
        match fs::remove_file(&path) {
            Ok(()) => {
                format!(
                    "{} was damaged. It has been deleted, and the next start downloads it again",
                    path.display()
                )
            }
            Err(error) => format!(
                "{} is damaged and cannot be deleted ({}). Without it the next start downloads it again",
                path.display(),
                error_text(&error)
            ),
        }
    }
}

/// Tries it for a minute. A virus scanner reads a new file as soon as it is closed, and Windows does not rename a file
/// that somebody reads.
fn rename(from: &Path, to: &Path, stop: &StopSwitch) -> io::Result<()> {
    const PAUSE: Duration = Duration::from_millis(500);
    const ATTEMPTS: u32 = 120;
    for _ in 1..ATTEMPTS {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        if stop.wait(PAUSE) {
            break;
        }
    }
    fs::rename(from, to)
}

/// Passes the bytes on and finds out whether they are the right ones.
struct CheckedOutput<'a, W> {
    target: W,
    file: &'a PublishedFile,
    digest: Sha256,
    /// Bytes that have not arrived yet.
    missing: u64,
    stop: &'a StopSwitch,
}

impl<W: Write> Write for CheckedOutput<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.stop.is_stopped() {
            return Err(io::Error::other("stopped"));
        }
        if bytes.len() as u64 > self.missing {
            return Err(io::Error::other("the file is longer than expected"));
        }
        let written = self.target.write(bytes)?;
        self.digest.update(&bytes[..written]);
        self.missing -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.target.flush()
    }
}

impl<'a, W> CheckedOutput<'a, W> {
    fn new(target: W, file: &'a PublishedFile, stop: &'a StopSwitch) -> Self {
        Self { target, file, digest: Sha256::new(), missing: file.bytes, stop }
    }

    /// Returns the target when everything has arrived.
    fn finish(self) -> Result<W, String> {
        if self.missing > 0 {
            return Err(format!("{} of {} bytes have not arrived", self.missing, self.file.bytes));
        }
        if hexadecimal(&self.digest.finalize()) != self.file.sha256 {
            return Err("the content is not the expected one".to_owned());
        }
        Ok(self.target)
    }
}

/// Tells the listener about a download, for a large file with every hundredth.
struct Progress<'a> {
    file: &'a PublishedFile,
    listener: &'a EngineListener,
    /// Number of bytes that is worth the next message. `None` after the last one.
    next: Option<u64>,
}

impl Progress<'_> {
    fn report(&mut self, done: u64) {
        const SMALLEST_STEP: u64 = 8 << 20;
        let total = self.file.bytes;
        if self.next.is_none_or(|next| done < next) {
            return;
        }
        let step = SMALLEST_STEP.max(total / 100);
        self.next = (done < total).then(|| total.min(done + step));
        (self.listener)(EngineEvent::Downloading { file: self.file.name.clone(), done, total });
    }
}

/// A network that does not work.
#[cfg(test)]
pub(crate) struct Unreachable;

#[cfg(test)]
impl ModelSource for Unreachable {
    fn download(
        &self,
        address: &str,
        _output: &mut dyn Write,
        _on_progress: &mut dyn FnMut(u64, u64),
        _stop: &StopSwitch,
    ) -> Result<(), String> {
        Err(format!("no way to {address}"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tempfile::TempDir;

    use super::*;

    /// Delivers these pieces, whatever is asked for.
    struct Pieces(&'static [&'static str]);

    impl ModelSource for Pieces {
        fn download(
            &self,
            _address: &str,
            output: &mut dyn Write,
            on_progress: &mut dyn FnMut(u64, u64),
            _stop: &StopSwitch,
        ) -> Result<(), String> {
            let mut done = 0;
            for piece in self.0 {
                output.write_all(piece.as_bytes()).map_err(|error| error.to_string())?;
                done += piece.len() as u64;
                on_progress(done, 0);
            }
            Ok(())
        }
    }

    /// Uses the switch halfway and does not care about it.
    struct StoppedHalfway;

    impl ModelSource for StoppedHalfway {
        fn download(
            &self,
            _address: &str,
            output: &mut dyn Write,
            _on_progress: &mut dyn FnMut(u64, u64),
            stop: &StopSwitch,
        ) -> Result<(), String> {
            output.write_all(b"he").unwrap();
            stop.stop();
            output.write_all(b"llo").map_err(|error| error.to_string())
        }
    }

    fn hello() -> PublishedFile {
        PublishedFile {
            name: "hello.bin".to_owned(),
            address: "https://models.invalid/hello.bin".to_owned(),
            bytes: 5,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        }
    }

    struct Fixture {
        folder: TempDir,
        store: ModelStore,
        events: Arc<Mutex<Vec<EngineEvent>>>,
    }

    impl Fixture {
        /// The folder of the store does not exist yet.
        fn new(source: impl ModelSource + 'static) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let store = ModelStore::new(folder.path().join("models"), Arc::new(source));
            Self { folder, store, events: Arc::default() }
        }

        fn put(&self, name: &str, content: &str) {
            fs::create_dir_all(&self.store.folder).unwrap();
            fs::write(self.store.folder.join(name), content).unwrap();
        }

        fn fetch(&self) -> Result<PathBuf, StartFailure> {
            let events = Arc::clone(&self.events);
            let listener: EngineListener = Arc::new(move |event| events.lock().unwrap().push(event));
            self.store.fetch(&hello(), &StopSwitch::new(), &listener)
        }

        fn files(&self) -> Vec<String> {
            let entries = fs::read_dir(self.folder.path().join("models")).unwrap();
            entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
        }

        fn reason(&self) -> String {
            match self.fetch() {
                Err(StartFailure::Failed(reason)) => reason,
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_file_that_is_there_needs_no_network() {
        let fixture = Fixture::new(Unreachable);
        fixture.put("hello.bin", "hello");
        assert_eq!(fixture.fetch(), Ok(fixture.store.folder.join("hello.bin")));
        assert!(fixture.events.lock().unwrap().is_empty());
    }

    #[test]
    fn a_missing_file_is_downloaded() {
        let fixture = Fixture::new(Pieces(&["he", "llo"]));
        let path = fixture.fetch().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "hello");
        assert_eq!(fixture.files(), ["hello.bin"]);
        let progress = |done| EngineEvent::Downloading { file: "hello.bin".to_owned(), done, total: 5 };
        assert_eq!(*fixture.events.lock().unwrap(), [progress(0), progress(5)]);
    }

    /// Holds the file for a moment after the download, like a virus scanner.
    #[cfg(windows)]
    struct Scanned(PathBuf);

    #[cfg(windows)]
    impl ModelSource for Scanned {
        fn download(
            &self,
            _address: &str,
            output: &mut dyn Write,
            _on_progress: &mut dyn FnMut(u64, u64),
            _stop: &StopSwitch,
        ) -> Result<(), String> {
            use std::os::windows::fs::OpenOptionsExt;
            use std::thread;

            const READ_AND_WRITE: u32 = 0b11;
            output.write_all(b"hello").unwrap();
            let partial = self.0.join("models/hello.bin.part");
            let scanner = fs::OpenOptions::new().read(true).share_mode(READ_AND_WRITE).open(partial).unwrap();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                drop(scanner);
            });
            Ok(())
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_virus_scanner_costs_no_second_download() {
        let folder = tempfile::tempdir().unwrap();
        let store =
            ModelStore::new(folder.path().join("models"), Arc::new(Scanned(folder.path().to_owned())));
        let fixture = Fixture { folder, store, events: Arc::default() };
        let path = fixture.fetch().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "hello");
        assert_eq!(fixture.files(), ["hello.bin"]);
    }

    #[test]
    fn an_incomplete_file_is_replaced() {
        let fixture = Fixture::new(Pieces(&["hello"]));
        fixture.put("hello.bin", "hel");
        fixture.put("hello.bin.part", "left over by a crash");
        let path = fixture.fetch().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "hello");
        assert_eq!(fixture.files(), ["hello.bin"]);
    }

    #[test]
    fn a_wrong_download_is_never_used() {
        let expected: [(&[&str], &str); 3] = [
            (&["hallo"], "the content is not the expected one"),
            (&["hel"], "2 of 5 bytes have not arrived"),
            (&["hel", "lo!"], "the file is longer than expected"),
        ];
        for (pieces, reason) in expected {
            let fixture = Fixture::new(Pieces(pieces));
            assert!(fixture.reason().contains(reason), "{}", fixture.reason());
            assert!(fixture.files().is_empty());
        }
    }

    #[test]
    fn without_a_network_the_message_says_what_belongs_where() {
        let fixture = Fixture::new(Unreachable);
        let expected = format!(
            "hello.bin cannot be downloaded (no way to https://models.invalid/hello.bin). It can be copied \
             by hand from https://models.invalid/hello.bin to {}",
            fixture.store.folder.display()
        );
        assert_eq!(fixture.reason(), expected);
    }

    #[test]
    fn a_damaged_file_is_deleted_when_its_content_is_checked() {
        let fixture = Fixture::new(Unreachable);
        let check = |stop: &StopSwitch| fixture.store.check_content(&hello(), stop);
        fixture.put("hello.bin", "hello");
        assert_eq!(check(&StopSwitch::new()), Ok(()));

        fixture.put("hello.bin", "hallo");
        let stopped = StopSwitch::new();
        stopped.stop();
        assert_eq!(check(&stopped), Ok(()));
        assert_eq!(fixture.files(), ["hello.bin"], "nobody has time to check it");

        let path = fixture.store.folder.join("hello.bin").display().to_string();
        let expected =
            format!("{path} was damaged. It has been deleted, and the next start downloads it again");
        assert_eq!(check(&StopSwitch::new()), Err(expected));
        assert!(fixture.files().is_empty());

        let gone = check(&StopSwitch::new()).unwrap_err();
        assert!(gone.starts_with(&format!("{path} cannot be read: ")), "{gone}");
        assert!(
            fixture.store.discard(&hello()).starts_with(&format!("{path} is damaged and cannot be deleted"))
        );
    }

    #[test]
    fn the_switch_ends_a_download() {
        let fixture = Fixture::new(StoppedHalfway);
        assert_eq!(fixture.fetch(), Err(StartFailure::Stopped));
        assert!(fixture.files().is_empty());
    }

    #[test]
    fn a_large_download_is_reported_in_steps() {
        let events: Arc<Mutex<Vec<u64>>> = Arc::default();
        let seen = Arc::clone(&events);
        let listener: EngineListener = Arc::new(move |event| match event {
            EngineEvent::Downloading { done, .. } => seen.lock().unwrap().push(done),
            other => panic!("{other:?}"),
        });
        let file = PublishedFile { bytes: 1_624_555_275, ..hello() };
        let mut progress = Progress { file: &file, listener: &listener, next: Some(0) };
        for done in (0..file.bytes).step_by(65_536).chain([file.bytes, file.bytes]) {
            progress.report(done);
        }
        let events = events.lock().unwrap();
        assert!((95..=101).contains(&events.len()), "{}", events.len());
        assert_eq!((events.first(), events.last()), (Some(&0), Some(&file.bytes)));
    }
}
