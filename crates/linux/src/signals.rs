//! Ending one process by its number.

use std::io;

/// The program gets no chance to save anything or to refuse.
#[cfg(unix)]
pub(crate) fn end_process(id: u32) -> io::Result<()> {
    use rustix::process::{Pid, Signal, kill_process};

    let pid = i32::try_from(id).ok().and_then(Pid::from_raw).ok_or(io::ErrorKind::InvalidInput)?;
    Ok(kill_process(pid, Signal::KILL)?)
}

#[cfg(not(unix))]
pub(crate) fn end_process(_id: u32) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn a_process_ends_without_being_asked() {
        let mut child = tool_fixtures::sleeper();
        end_process(child.id()).unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(9));
    }

    /// For the system these numbers stand for groups of processes, one of them for our own.
    #[test]
    fn numbers_that_mean_a_group_are_refused() {
        assert!(end_process(0).is_err());
        assert!(end_process(u32::MAX).is_err());
    }
}
