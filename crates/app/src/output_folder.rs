//! The folder for screenshots, videos and `activity.log`.

use std::path::PathBuf;
use std::sync::Arc;

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clock::WallClock;
use tool_core::config::Settings;
use tool_os::error_text;

use crate::log_file::ActivityLogFile;
use crate::runtime::platform::ProgramLog;

/// The one of the default settings when the real ones cannot be read.
pub fn path(settings: &Result<Settings, String>) -> PathBuf {
    match settings {
        Ok(settings) => settings.screen.output_dir.clone(),
        Err(_) => Settings::default().screen.output_dir,
    }
}

pub fn activity_log(settings: &Result<Settings, String>) -> PathBuf {
    path(settings).join("activity.log")
}

/// The program must not work without `activity.log`. So the settings become an error when it cannot be written, and the
/// lines go to the log of the program.
pub fn open_activity_log(
    settings: Result<Settings, String>,
    clock: Arc<dyn WallClock>,
    program_log: &Arc<dyn ProgramLog>,
) -> (Result<Settings, String>, Arc<dyn ActivityLog>) {
    let path = activity_log(&settings);
    match ActivityLogFile::create(&path, clock) {
        Ok(log) => (settings, Arc::new(log)),
        Err(error) => {
            let reason = format!("{} cannot be written: {}", path.display(), error_text(&error));
            (settings.and(Err(reason)), Arc::new(LogElsewhere(Arc::clone(program_log))))
        }
    }
}

/// Stands in for `activity.log` when that cannot be written.
struct LogElsewhere(Arc<dyn ProgramLog>);

impl ActivityLog for LogElsewhere {
    fn write(&self, _: Severity, line: &str) {
        self.0.line(line);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;

    use tool_core::config::ScreenSettings;
    use tool_os::SystemClock;

    use super::*;

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl ProgramLog for Lines {
        fn line(&self, text: &str) {
            self.0.lock().unwrap().push(text.to_owned());
        }
    }

    fn settings_with(output_dir: PathBuf) -> Settings {
        Settings { screen: ScreenSettings { output_dir, ..ScreenSettings::default() }, ..Settings::default() }
    }

    #[test]
    fn the_log_is_written_where_the_menu_looks_for_it() {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings_with(folder.path().join("records"));
        let lines = Arc::new(Lines::default());
        let program_log: Arc<dyn ProgramLog> = Arc::<Lines>::clone(&lines);
        let (opened, log) = open_activity_log(Ok(settings.clone()), Arc::new(SystemClock), &program_log);
        log.info("a line");
        assert_eq!(opened, Ok(settings));
        assert!(fs::read_to_string(activity_log(&opened)).unwrap().contains("a line"));
        assert!(lines.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_program_does_not_work_without_its_log() {
        let folder = tempfile::tempdir().unwrap();
        let output_dir = folder.path().join("records");
        fs::write(&output_dir, "a file with the name of the folder").unwrap();
        let reason = format!("{} cannot be written: ", output_dir.join("activity.log").display());
        let lines = Arc::new(Lines::default());
        let program_log: Arc<dyn ProgramLog> = Arc::<Lines>::clone(&lines);
        let settings = Ok(settings_with(output_dir));
        let (settings, log) = open_activity_log(settings, Arc::new(SystemClock), &program_log);
        let error = settings.unwrap_err();
        assert!(error.starts_with(&reason), "{error}");
        log.info("a line");
        assert_eq!(*lines.0.lock().unwrap(), ["a line"]);
    }
}
