//! The port through which every module writes to `activity.log`.

/// How serious one line of the log is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
    Critical,
}

/// Appends lines to `activity.log`.
///
/// A line begins with its padded tag, for example `VOICE_OK     | duration=1.20s`. Writing never fails
/// from the point of view of the caller: a full disk must not stop a dictation.
pub trait ActivityLog: Send + Sync {
    fn write(&self, severity: Severity, line: &str);

    fn info(&self, line: &str) {
        self.write(Severity::Info, line);
    }

    fn warning(&self, line: &str) {
        self.write(Severity::Warning, line);
    }

    fn error(&self, line: &str) {
        self.write(Severity::Error, line);
    }
}
