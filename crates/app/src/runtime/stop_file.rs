//! The file with which a script asks the program to end.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use tool_core::activity_log::ActivityLog;
use tool_os::error_text;

pub(super) struct StopFile {
    path: PathBuf,
    log: Arc<dyn ActivityLog>,
    /// The file that is there now has been obeyed, or belongs to an earlier run. It only has to be deleted.
    is_settled: bool,
    /// The log already says that something is wrong with the file.
    has_failed: bool,
}

impl StopFile {
    pub(super) fn new(path: PathBuf, log: Arc<dyn ActivityLog>) -> Self {
        Self { path, log, is_settled: false, has_failed: false }
    }

    /// Removes a request that was meant for an earlier run, and creates the folder for the next one.
    pub(super) fn prepare(&mut self) {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        let prepared = fs::create_dir_all(folder).and_then(|()| match fs::remove_file(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        });
        if let Err(error) = prepared {
            self.is_settled = true;
            self.log.error(&format!("SHUTDOWN     | failed to prepare sentinel: {}", error_text(&error)));
        }
    }

    /// Calls `stop` when the file has appeared, and deletes the file.
    ///
    /// In this order: whoever has created the file may still have it open, which must not delay the end.
    pub(super) fn check(&mut self, stop: impl FnOnce()) {
        match self.obey(stop) {
            Ok(()) => self.has_failed = false,
            Err(error) => {
                if !self.has_failed {
                    let error = error_text(&error);
                    self.log.error(&format!("SHUTDOWN     | sentinel check failed: {error}"));
                }
                self.has_failed = true;
            }
        }
    }

    fn obey(&mut self, stop: impl FnOnce()) -> io::Result<()> {
        if self.path.try_exists()? {
            if !self.is_settled {
                self.is_settled = true;
                self.log.info("SHUTDOWN     | sentinel requested stop");
                stop();
            }
            fs::remove_file(&self.path)?;
        }
        self.is_settled = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tempfile::TempDir;
    use tool_core::activity_log::Severity;

    use super::*;

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl ActivityLog for Lines {
        fn write(&self, _: Severity, line: &str) {
            let beginning = line.split(':').next().unwrap_or(line);
            self.0.lock().unwrap().push(beginning.to_owned());
        }
    }

    struct Script {
        folder: TempDir,
        log: Arc<Lines>,
        file: StopFile,
    }

    impl Script {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let log = Arc::new(Lines::default());
            let file = StopFile::new(folder.path().join("state").join("whisper.shutdown"), log.clone());
            Self { folder, log, file }
        }

        /// How often the program is asked to stop in one round.
        fn check(&mut self) -> u32 {
            let mut requests = 0;
            self.file.check(|| requests += 1);
            requests
        }

        fn log(&self) -> Vec<String> {
            self.log.0.lock().unwrap().clone()
        }
    }

    #[test]
    fn every_new_file_is_one_request() {
        let mut script = Script::new();
        script.file.prepare();
        assert_eq!(script.check(), 0);
        for _ in 0..2 {
            fs::write(&script.file.path, "stop\r\n").unwrap();
            assert_eq!(script.check(), 1);
            assert!(!script.file.path.exists());
            assert_eq!(script.check(), 0);
        }
        assert_eq!(script.log(), ["SHUTDOWN     | sentinel requested stop"; 2]);
    }

    #[test]
    fn an_old_request_does_not_stop_a_new_program() {
        let mut script = Script::new();
        fs::create_dir(script.folder.path().join("state")).unwrap();
        fs::write(&script.file.path, "").unwrap();
        script.file.prepare();
        assert!(!script.file.path.exists());
        assert_eq!(script.check(), 0);
        assert_eq!(script.log(), [""; 0]);
    }

    /// A folder with the name of the file is there and cannot be deleted like a file. This is the simplest
    /// picture of a file that another program holds open.
    fn block(script: &Script) {
        fs::create_dir_all(&script.file.path).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_deleted_stops_the_program_once() {
        let mut script = Script::new();
        block(&script);
        assert_eq!([script.check(), script.check(), script.check()], [1, 0, 0]);
        let expected = ["SHUTDOWN     | sentinel requested stop", "SHUTDOWN     | sentinel check failed"];
        assert_eq!(script.log(), expected, "the log must not grow with every round");

        fs::remove_dir(&script.file.path).unwrap();
        assert_eq!(script.check(), 0);
        fs::write(&script.file.path, "").unwrap();
        assert_eq!(script.check(), 1, "this is a new request");
    }

    #[test]
    fn an_old_request_that_cannot_be_deleted_does_not_stop_a_new_program() {
        let mut script = Script::new();
        block(&script);
        script.file.prepare();
        assert_eq!([script.check(), script.check()], [0, 0]);
        let expected = ["SHUTDOWN     | failed to prepare sentinel", "SHUTDOWN     | sentinel check failed"];
        assert_eq!(script.log(), expected);
    }

    #[test]
    fn a_folder_that_cannot_be_created_is_no_reason_to_stop() {
        let mut script = Script::new();
        fs::write(script.folder.path().join("state"), "a file in the place of the folder").unwrap();
        script.file.prepare();
        assert_eq!(script.check(), 0);
        assert_eq!(script.log()[0], "SHUTDOWN     | failed to prepare sentinel");
    }
}
