//! Child processes that must not outlive this program.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use std::ptr;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};

use super::check;

/// Processes that end together with this value, with everything they have started.
///
/// Windows ends them as well when this program is killed or crashes.
pub struct ProcessGroup {
    job: OwnedHandle,
}

impl ProcessGroup {
    pub fn new() -> io::Result<Self> {
        // SAFETY: null asks for default security and no name; a valid handle is owned by nobody else.
        let job = unsafe {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(job)
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the pointer and the size describe `limits`.
        check(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        })?;
        Ok(Self { job })
    }

    /// Call it right after the start: what the process has started before stays outside.
    pub fn add(&self, process: &Child) -> io::Result<()> {
        // SAFETY: both handles are open during the call.
        check(unsafe { AssignProcessToJobObject(self.job.as_raw_handle(), process.as_raw_handle()) })
    }

    /// Ends all processes of the group now.
    pub fn terminate(&self) -> io::Result<()> {
        const EXIT_CODE: u32 = 1;
        // SAFETY: the handle is open during the call.
        check(unsafe { TerminateJobObject(self.job.as_raw_handle(), EXIT_CODE) })
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use tool_fixtures::sleeper;

    use super::*;
    use crate::command::detach_from_terminal;

    #[test]
    fn processes_end_with_the_group() {
        let group = ProcessGroup::new().unwrap();
        let mut process = sleeper();
        group.add(&process).unwrap();
        assert!(process.try_wait().unwrap().is_none());
        drop(group);
        process.wait().unwrap();
    }

    #[test]
    fn terminate_ends_processes_at_once() {
        let group = ProcessGroup::new().unwrap();
        let mut process = sleeper();
        group.add(&process).unwrap();
        group.terminate().unwrap();
        assert_eq!(process.wait().unwrap().code(), Some(1));
    }

    #[test]
    fn what_a_process_has_started_ends_with_the_group() {
        let group = ProcessGroup::new().unwrap();
        let mut command = Command::new("cmd");
        // It waits for a line before it starts the other program.
        command.args(["/d", "/c", "set /p line=& ping -n 60 127.0.0.1"]);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        detach_from_terminal(&mut command);
        let mut shell = command.spawn().unwrap();
        group.add(&shell).unwrap();
        shell.stdin.take().unwrap().write_all(b"go\r\n").unwrap();
        let mut output = shell.stdout.take().unwrap();
        // Only the other program writes.
        output.read_exact(&mut [0]).unwrap();
        let started = Instant::now();
        group.terminate().unwrap();
        // The output ends when nobody can write any more.
        output.read_to_end(&mut Vec::new()).unwrap();
        assert!(started.elapsed() < Duration::from_secs(40));
        shell.wait().unwrap();
    }
}
