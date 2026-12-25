//! The file with the chosen microphone, on a real disk.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use tempfile::TempDir;
use tool_audio::{OverrideChange, OverrideFile};
use tool_fixtures::{Case, document, replay};

const SECOND: Duration = Duration::from_secs(1);

/// The folder disappears together with the first part.
fn place_for_file() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("whisper.input_device");
    (folder, path)
}

/// `None` for a file that does not exist.
fn content(recorded: &Value) -> Option<Vec<u8>> {
    let digits = recorded.as_str()?;
    let byte = |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).expect("two digits");
    Some((0..digits.len()).step_by(2).map(byte).collect())
}

/// Puts a file there that was changed so many seconds after 1970.
fn put(path: &Path, content: &[u8], changed_at: u32) {
    fs::write(path, content).expect("a new file");
    let file = fs::File::options().write(true).open(path).expect("the new file");
    file.set_modified(SystemTime::UNIX_EPOCH + SECOND * changed_at).expect("another time");
}

fn changed_to(microphone: &str) -> Option<OverrideChange> {
    Some(OverrideChange { microphone: Some(microphone.to_owned()) })
}

const CLEARED: Option<OverrideChange> = Some(OverrideChange { microphone: None });

/// An [`OverrideFile`] and a clock that is moved by hand.
struct Watch {
    file: OverrideFile,
    now: Instant,
}

impl Watch {
    fn new(path: &Path) -> Self {
        Self { file: OverrideFile::new(path.to_owned()), now: Instant::now() }
    }

    /// Looks at the file, then lets a second pass.
    fn look(&mut self) -> io::Result<Option<OverrideChange>> {
        let change = self.file.poll_change(self.now);
        self.now += SECOND;
        change
    }
}

#[test]
fn reading_replays_recorded_files() {
    let cases = document(env!("CARGO_MANIFEST_DIR"), "override_read")["cases"].take();
    for (index, case) in cases.as_array().unwrap().iter().enumerate() {
        let (_folder, path) = place_for_file();
        if let Some(content) = content(&case["input"]) {
            put(&path, &content, 0);
        }
        let result = OverrideFile::new(path).read();
        match case.get("output") {
            Some(microphone) => assert_eq!(result.unwrap().as_deref(), microphone.as_str(), "case {index}"),
            None => assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData, "case {index}"),
        }
    }
}

/// Files that are treated differently on purpose. Each difference has a test of its own.
const CHANGED: &[(usize, &str)] = &[
    (4, "an empty file does not count at once"),
    (5, "an unreadable file does not change the microphone"),
    (6, "an unreadable file does not change the microphone"),
];

#[test]
fn polling_replays_recorded_files() {
    replay(env!("CARGO_MANIFEST_DIR"), "override_poll", CHANGED, |Case { index, input, output }| {
        let (_folder, path) = place_for_file();
        let mut file = OverrideFile::new(path.clone());
        let begin = Instant::now();
        // Some sessions were recorded without a pause between two looks.
        let has_pause = input["min_interval_s"].as_f64().unwrap() > 0.0;
        for (number, step) in input["steps"].as_array().unwrap().iter().enumerate() {
            match content(&step["content_hex"]) {
                Some(content) => put(&path, &content, step["mtime_ns"].as_u64().unwrap() as u32),
                None if path.exists() => fs::remove_file(&path).unwrap(),
                None => {}
            }
            let time = if has_pause { step["at"].as_f64().unwrap() } else { number as f64 };
            let change = file.poll_change(begin + Duration::from_secs_f64(time)).unwrap();

            let recorded = &output[number];
            let microphone = recorded["override"].as_str().map(str::to_owned);
            let expected = (recorded["changed"] == true).then_some(OverrideChange { microphone });
            assert_eq!(change, expected, "case {index}, step {number}");
        }
    });
}

#[test]
fn a_file_that_is_being_written_does_not_reset_the_microphone() {
    let (_folder, path) = place_for_file();
    let mut watch = Watch::new(&path);
    put(&path, b"HP 320\r\n", 1);
    assert_eq!(watch.look().unwrap(), changed_to("HP 320"));

    put(&path, b"", 2);
    assert_eq!(watch.look().unwrap(), None);
    put(&path, b"Realtek\r\n", 3);
    assert_eq!(watch.look().unwrap(), changed_to("Realtek"));
}

#[test]
fn a_file_that_stays_empty_resets_the_microphone() {
    let (_folder, path) = place_for_file();
    let mut watch = Watch::new(&path);
    put(&path, b"HP 320\r\n", 1);
    assert_eq!(watch.look().unwrap(), changed_to("HP 320"));

    put(&path, b"\r\n", 2);
    assert_eq!(watch.look().unwrap(), None);
    assert_eq!(watch.look().unwrap(), CLEARED);
    assert_eq!(watch.look().unwrap(), None);
}

#[test]
fn an_unreadable_file_is_reported_once_and_read_again() {
    const NOT_UTF_8: &[u8] = b"\xcc\xe8\xea\xf0\xee";
    let (_folder, path) = place_for_file();
    let mut watch = Watch::new(&path);
    put(&path, b"HP 320\r\n", 1);
    assert_eq!(watch.look().unwrap(), changed_to("HP 320"));

    put(&path, NOT_UTF_8, 2);
    assert_eq!(watch.look().unwrap_err().kind(), ErrorKind::InvalidData);
    assert_eq!(watch.look().unwrap(), None);

    // Same time and same length.
    put(&path, b"Array", 2);
    assert_eq!(watch.look().unwrap(), changed_to("Array"));
    put(&path, NOT_UTF_8, 3);
    assert!(watch.look().is_err(), "a new failure is news");
}

#[cfg(windows)]
#[test]
fn a_locked_file_is_read_as_soon_as_it_is_free() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_folder, path) = place_for_file();
    let mut watch = Watch::new(&path);
    put(&path, b"Realtek\r\n", 1);
    let lock = fs::File::options().read(true).share_mode(0).open(&path).unwrap();
    assert!(watch.look().is_err());
    drop(lock);
    assert_eq!(watch.look().unwrap(), changed_to("Realtek"));
}

#[test]
fn what_the_menu_writes_can_be_read() {
    let (folder, _) = place_for_file();
    let path = folder.path().join("new folder").join("whisper.input_device");
    let file = OverrideFile::new(path.clone());
    file.clear().unwrap();
    assert_eq!(file.read().unwrap(), None);
    for microphone in ["Микрофон (HP 320 FHD Webcam)", "Array (Intel® Smart", "default", "12"] {
        file.write(microphone).unwrap();
        assert_eq!(file.read().unwrap().as_deref(), Some(microphone));
    }
    assert_eq!(fs::read(&path).unwrap(), b"12\r\n");
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "no draft stays behind");

    file.clear().unwrap();
    assert_eq!(file.read().unwrap(), None);
}

#[test]
fn a_choice_that_cannot_be_saved_leaves_no_draft() {
    let (folder, path) = place_for_file();
    // Nothing can replace a folder.
    fs::create_dir(&path).unwrap();
    assert!(OverrideFile::new(path).write("Realtek").is_err());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}
