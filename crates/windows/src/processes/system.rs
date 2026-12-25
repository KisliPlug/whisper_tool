//! The processes of the system.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tool_os::windows::text_until_zero;
use windows_sys::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, FALSE, FILETIME, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, IsProcessCritical, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject,
};

use super::ProcessCalls;
use super::process_table::Process;
use crate::system_calls::SystemCalls;

/// Usually a process ends at once. A driver that does not answer can hold it.
const END_LIMIT: Duration = Duration::from_secs(10);

impl ProcessCalls for SystemCalls {
    fn running(&self) -> io::Result<Vec<Process>> {
        // SAFETY: the call has no preconditions, and nobody else owns a valid handle.
        let snapshot = unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(snapshot)
        };
        let size = size_of::<PROCESSENTRY32W>() as u32;
        let mut entry = PROCESSENTRY32W { dwSize: size, ..PROCESSENTRY32W::default() };
        let mut processes = Vec::new();
        // SAFETY: the handle is open, and `entry` tells its size.
        let mut has_entry = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) != 0 };
        while has_entry {
            processes.push(describe(&entry));
            // SAFETY: as above.
            has_entry = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) != 0 };
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
            return Err(error);
        }
        // The first one stands for the time in which nothing runs.
        processes.retain(|process| process.id != 0);
        Ok(processes)
    }

    fn end(&self, processes: &[&Process]) -> Vec<u32> {
        // An open handle keeps the number from being used again. So open all of them before the first end.
        let victims: Vec<Victim> = processes.iter().copied().map(Victim::find).collect();
        for victim in &victims {
            victim.terminate();
        }
        let deadline = Instant::now() + END_LIMIT;
        let gone = processes.iter().zip(&victims).filter(|(_, victim)| victim.is_gone_by(deadline));
        gone.map(|(process, _)| process.id).collect()
    }
}

enum Victim {
    Running(OwnedHandle),
    /// It has ended since the list was made.
    Gone,
    /// The system does not let us end it, or it would not survive that itself.
    Protected,
}

impl Victim {
    fn find(process: &Process) -> Self {
        let access = PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        match open(process.id, access) {
            Ok(_) if process.started.is_none() => Self::Protected,
            // The number belongs to another process by now.
            Ok(handle) if start_time(&handle) != process.started => Self::Gone,
            Ok(handle) if is_critical(&handle) => Self::Protected,
            Ok(handle) => Self::Running(handle),
            Err(error) if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) => Self::Gone,
            Err(_) => Self::Protected,
        }
    }

    fn terminate(&self) {
        const EXIT_CODE: u32 = 1;
        if let Self::Running(process) = self {
            // Fails when the process is already ending. The wait tells whether it ends.
            // SAFETY: the handle is open.
            unsafe { TerminateProcess(process.as_raw_handle(), EXIT_CODE) };
        }
    }

    /// Waits for the end, but not longer than that.
    fn is_gone_by(&self, deadline: Instant) -> bool {
        match self {
            Self::Running(process) => {
                let limit = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
                // SAFETY: the handle is open.
                unsafe { WaitForSingleObject(process.as_raw_handle(), limit) == WAIT_OBJECT_0 }
            }
            Self::Gone => true,
            Self::Protected => false,
        }
    }
}

fn describe(entry: &PROCESSENTRY32W) -> Process {
    let id = entry.th32ProcessID;
    let process = open(id, PROCESS_QUERY_LIMITED_INFORMATION).ok();
    Process {
        id,
        parent: entry.th32ParentProcessID,
        name: without_extension(&text_until_zero(&entry.szExeFile)).to_owned(),
        started: process.as_ref().and_then(start_time),
        program: process.as_ref().and_then(program_path),
    }
}

fn without_extension(file_name: &str) -> &str {
    const EXTENSION: &str = ".exe";
    let start = file_name.len().saturating_sub(EXTENSION.len());
    match file_name.split_at_checked(start) {
        Some((name, extension)) if extension.eq_ignore_ascii_case(EXTENSION) => name,
        _ => file_name,
    }
}

fn open(id: u32, access: PROCESS_ACCESS_RIGHTS) -> io::Result<OwnedHandle> {
    // SAFETY: the call has no preconditions, and nobody else owns a valid handle.
    unsafe {
        let process = OpenProcess(access, FALSE, id);
        if process.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(OwnedHandle::from_raw_handle(process))
        }
    }
}

/// In steps of 100 ns.
fn start_time(process: &OwnedHandle) -> Option<u64> {
    let [mut started, mut ended, mut in_kernel, mut in_program] = [FILETIME::default(); 4];
    // SAFETY: the handle is open, and the call writes to these variables only.
    let is_known = unsafe {
        let process = process.as_raw_handle();
        GetProcessTimes(process, &mut started, &mut ended, &mut in_kernel, &mut in_program) != 0
    };
    is_known.then(|| (u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime))
}

fn program_path(process: &OwnedHandle) -> Option<PathBuf> {
    let mut path = [0_u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is open, and `length` tells the size of `path`.
    let is_known = unsafe {
        let process = process.as_raw_handle();
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0
    };
    is_known.then(|| text_until_zero(&path).into())
}

/// Windows itself stops with an error when one of these ends.
fn is_critical(process: &OwnedHandle) -> bool {
    let mut is_critical = FALSE;
    // SAFETY: the handle is open, and the call writes to the variable only.
    let is_known = unsafe { IsProcessCritical(process.as_raw_handle(), &mut is_critical) != 0 };
    !is_known || is_critical != FALSE
}

#[cfg(test)]
mod tests {
    use std::process;

    use tool_fixtures::sleeper;

    use super::*;
    use crate::processes::process_table::ProcessTable;

    fn find(id: u32) -> Process {
        SystemCalls.running().unwrap().into_iter().find(|process| process.id == id).unwrap()
    }

    #[test]
    fn the_list_tells_who_is_running() {
        let mut child = sleeper();
        let (own, ping) = (find(process::id()), find(child.id()));
        let table = ProcessTable(SystemCalls.running().unwrap());
        child.kill().unwrap();
        child.wait().unwrap();

        let own_file = std::env::current_exe().unwrap();
        assert_eq!(own.name, own_file.file_stem().unwrap().to_str().unwrap());
        assert_eq!(own.program.unwrap().file_name(), own_file.file_name());
        assert_eq!((ping.name.to_lowercase().as_str(), ping.parent), ("ping", own.id));
        let ping_folder = ping.program.as_deref().unwrap().parent().unwrap();
        assert!(table.installation(own.id, ping_folder).contains(&ping.id));
        assert!(!table.installation(own.id, own_file.parent().unwrap()).contains(&ping.id));
    }

    #[test]
    fn processes_are_gone_when_the_call_returns() {
        let mut child = sleeper();
        let process = find(child.id());
        assert_eq!(SystemCalls.end(&[&process]), [process.id]);
        assert_eq!(child.wait().unwrap().code(), Some(1));
        // What has ended before counts as well.
        assert_eq!(SystemCalls.end(&[&process]), [process.id]);
    }

    #[test]
    fn another_process_with_the_same_number_goes_on() {
        let mut child = sleeper();
        let earlier = Process { started: Some(0), ..find(child.id()) };
        let unknown = Process { started: None, ..earlier.clone() };
        assert_eq!(SystemCalls.end(&[&earlier]), [earlier.id]);
        assert!(SystemCalls.end(&[&unknown]).is_empty());
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn only_the_usual_extension_is_left_out() {
        for (file_name, name) in [
            ("Notepad.EXE", "Notepad"),
            ("my.app.exe", "my.app"),
            ("saver.scr", "saver.scr"),
            ("exe", "exe"),
            ("Имя.exe", "Имя"),
            ("Реестр", "Реестр"),
        ] {
            assert_eq!(without_extension(file_name), name);
        }
    }
}
