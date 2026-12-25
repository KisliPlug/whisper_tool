//! Opens logs and folders for the user.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{io, ptr, thread};

use tool_os::windows::wide;
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::core::w;

use crate::report::report_failure;

/// Something that the menu can open. It may not exist yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Log(PathBuf),
    Folder(PathBuf),
}

/// What is opened in the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Notepad(PathBuf),
    Explorer(PathBuf),
}

/// Instead of a missing log its folder opens, instead of a missing folder the nearest one above it.
pub fn find_target(place: &Place, exists: &dyn Fn(&Path) -> bool) -> Option<Target> {
    let folder = match place {
        Place::Log(file) if exists(file) => return Some(Target::Notepad(file.clone())),
        Place::Log(file) => file.parent().filter(|folder| exists(folder)),
        Place::Folder(folder) => folder.ancestors().find(|folder| exists(folder)),
    };
    folder.map(|folder| Target::Explorer(folder.to_owned()))
}

/// Tests replace it, because nothing may open on the desktop of the person who runs them.
pub(crate) trait Viewer {
    /// Does not make the caller wait.
    fn open(&self, place: &Place);
}

pub(crate) struct DesktopViewer;

impl Viewer for DesktopViewer {
    /// Only a worker can wait for a network drive that does not answer.
    fn open(&self, place: &Place) {
        let place = place.clone();
        in_background(move || report_failure("open a log or folder", open_now(&place)));
    }
}

fn in_background(work: impl FnOnce() + Send + 'static) {
    let worker = thread::Builder::new().name("viewer".to_owned()).spawn(work);
    report_failure("start a thread", worker.map(drop));
}

fn open_now(place: &Place) -> io::Result<()> {
    match find_target(place, &|path| path.exists()) {
        Some(Target::Notepad(file)) => start_notepad(&file),
        Some(Target::Explorer(folder)) => open_folder(&folder),
        None => Ok(()),
    }
}

fn start_notepad(file: &Path) -> io::Result<()> {
    let mut notepad = Command::new("notepad.exe");
    notepad.arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    notepad.spawn().map(drop)
}

/// Lets Windows choose the program, because some people have replaced the Explorer.
fn open_folder(folder: &Path) -> io::Result<()> {
    /// Greater values mean success, the others are error codes.
    const LAST_ERROR: isize = 32;
    let path = wide(folder);
    let model = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
    // SAFETY: the texts end with zero and live until the call returns. Extensions of the Explorer need
    // COM, which is given back only if this thread has got it.
    let result = unsafe {
        let initialized = CoInitializeEx(ptr::null(), model as u32) >= 0;
        let (none, open) = (ptr::null(), w!("open"));
        let result = ShellExecuteW(ptr::null_mut(), open, path.as_ptr(), none, none, SW_SHOWNORMAL);
        if initialized {
            CoUninitialize();
        }
        result as isize
    };
    if result > LAST_ERROR { Ok(()) } else { Err(io::Error::from_raw_os_error(result as i32)) }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_missing_folder_is_replaced_by_the_nearest_one_above() {
        let place = Place::Folder(PathBuf::from(r"D:\records\2024\may"));
        let target = |existing: &'static str| find_target(&place, &|path| path == Path::new(existing));
        assert_eq!(target(r"D:\records\2024\may"), Some(Target::Explorer(r"D:\records\2024\may".into())));
        assert_eq!(target(r"D:\records"), Some(Target::Explorer(r"D:\records".into())));
        assert_eq!(target(r"D:\"), Some(Target::Explorer(r"D:\".into())));
        assert_eq!(target(r"C:\"), None);
    }

    #[test]
    fn opening_happens_on_another_thread() {
        let (sender, receiver) = mpsc::channel();
        in_background(move || sender.send(thread::current().id()).unwrap());
        let worker = receiver.recv_timeout(Duration::from_secs(60)).unwrap();
        assert_ne!(worker, thread::current().id());
    }

    #[test]
    fn a_place_without_any_folder_opens_nothing() {
        open_now(&Place::Log(PathBuf::from(r"C:\no such folder\no such file.log"))).unwrap();
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn notepad_and_the_explorer_open() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        open_now(&Place::Log(manifest)).unwrap();
        open_now(&Place::Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("missing"))).unwrap();
    }
}
