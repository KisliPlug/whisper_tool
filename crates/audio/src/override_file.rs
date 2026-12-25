//! The microphone that the user has chosen in the tray menu, or by hand, instead of the configured one.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use std::{fs, io};

use tool_core::text::is_space;

/// The file changes at the speed of a human.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// A small text file whose first line names the microphone. It outlives the program.
#[derive(Debug)]
pub struct OverrideFile {
    path: PathBuf,
    next_poll: Option<Instant>,
    /// What the file looked like when its content was reported. `None` before the first report.
    reported: Option<Stamp>,
    /// The same for an empty file that has not been reported yet.
    empty: Option<Stamp>,
    is_failing: bool,
}

/// Time of the last change and length of the file. `None` when it does not exist.
type Stamp = Option<(SystemTime, u64)>;

/// The content of the file after a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverrideChange {
    /// `None` when the file is missing or empty. The configuration decides then.
    pub microphone: Option<String>,
}

impl OverrideFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path, next_poll: None, reported: None, empty: None, is_failing: false }
    }

    /// The text that names the microphone. `None` when the file is missing or empty.
    pub fn read(&self) -> io::Result<Option<String>> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(first_line(&text).map(str::to_owned)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whoever reads the file meanwhile gets the old text or the new one, but nothing in between.
    pub fn write(&self, microphone: &str) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let draft = self.path.with_added_extension("new");
        fs::write(&draft, format!("{microphone}\r\n"))?;
        fs::rename(&draft, &self.path).inspect_err(|_| {
            // A draft that cannot be deleted does no harm. The next choice overwrites it.
            let _ = fs::remove_file(&draft);
        })
    }

    /// Lets the configuration decide again.
    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// The content, if the file has changed since the last report. The first look at it counts as a change.
    ///
    /// However often this is called, it looks at the file once per second at most. An empty file counts when
    /// it is still empty at the next look: another program may be about to write into it. A file that cannot
    /// be read is no change. The first failure is an error, the following ones are not reported.
    pub fn poll_change(&mut self, now: Instant) -> io::Result<Option<OverrideChange>> {
        if self.next_poll.is_some_and(|next_poll| now < next_poll) {
            return Ok(None);
        }
        self.next_poll = now.checked_add(POLL_INTERVAL);
        let change = self.change();
        let was_failing = std::mem::replace(&mut self.is_failing, change.is_err());
        if was_failing && change.is_err() { Ok(None) } else { change }
    }

    fn change(&mut self) -> io::Result<Option<OverrideChange>> {
        // Taken before the text, so that a change in between is noticed next time.
        let stamp = self.stamp()?;
        if self.reported == Some(stamp) {
            return Ok(None);
        }
        let microphone = self.read()?;
        let is_empty = stamp.is_some() && microphone.is_none();
        if is_empty && self.empty.replace(stamp) != Some(stamp) {
            return Ok(None);
        }
        self.reported = Some(stamp);
        Ok(Some(OverrideChange { microphone }))
    }

    fn stamp(&self) -> io::Result<Stamp> {
        match fs::metadata(&self.path) {
            Ok(metadata) => Ok(Some((metadata.modified()?, metadata.len()))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Without the spaces around it. Blank lines do not count.
fn first_line(text: &str) -> Option<&str> {
    // Some editors put a byte order mark in front of the text.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.split(is_line_end).map(|line| line.trim_matches(is_space)).find(|line| !line.is_empty())
}

/// Every character that has ended a line of this file so far.
fn is_line_end(character: char) -> bool {
    matches!(character, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}
