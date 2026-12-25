//! One running copy per logon session.

use std::io;
use std::marker::PhantomData;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::time::Duration;

use tool_os::windows::wide;
use windows_sys::Win32::Foundation::{FALSE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

/// The tray program of the versions before 1.0 uses the same name, so it never runs next to this one. A
/// `python main.py` without it has no such name.
pub(crate) const NAME: &str = r"Local\WHISPER_SCREEN_TOOLS_TRAY_SINGLE_INSTANCE";

/// Proof that this copy is the only one. Windows ties it to the thread that has taken it: when that thread ends, the next
/// copy may start.
pub(crate) struct SingleInstance {
    mutex: OwnedHandle,
    stays_on_its_thread: PhantomData<*const ()>,
}

impl SingleInstance {
    /// `None` when another copy is running and does not end within `patience`.
    pub(crate) fn acquire(name: &str, patience: Duration) -> io::Result<Option<Self>> {
        let name = wide(name);
        // SAFETY: `name` ends with a zero and outlives the call.
        let mutex = unsafe { CreateMutexW(ptr::null(), FALSE, name.as_ptr()) };
        if mutex.is_null() {
            let error = io::Error::last_os_error();
            // The mutex of a copy that runs as administrator is not for others.
            let is_taken = error.kind() == io::ErrorKind::PermissionDenied;
            return if is_taken { Ok(None) } else { Err(error) };
        }
        // SAFETY: the handle is valid, and nobody else owns it.
        let mutex = unsafe { OwnedHandle::from_raw_handle(mutex) };
        let milliseconds = u32::try_from(patience.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is open during the call.
        match unsafe { WaitForSingleObject(mutex.as_raw_handle(), milliseconds) } {
            // Abandoned: the other copy has crashed.
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self { mutex, stays_on_its_thread: PhantomData })),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // A failure would mean that another thread owns the mutex. Closing the handle is all that is left then.
        // SAFETY: the handle is open during the call.
        unsafe { ReleaseMutex(self.mutex.as_raw_handle()) };
    }
}

#[cfg(test)]
mod tests {
    use std::process;
    use std::sync::mpsc;
    use std::thread;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

    use super::*;

    fn unused_name(test: &str) -> String {
        format!(r"Local\whisper-tool-test-{}-{test}", process::id())
    }

    /// What another copy, played by a thread, would find.
    fn other_copy_may_start(name: &str) -> bool {
        thread::scope(|scope| {
            scope.spawn(|| SingleInstance::acquire(name, Duration::ZERO).unwrap().is_some()).join().unwrap()
        })
    }

    #[test]
    fn a_second_copy_is_refused_until_the_first_has_ended() {
        let name = unused_name("second");
        let first = SingleInstance::acquire(&name, Duration::ZERO).unwrap().unwrap();
        assert!(!other_copy_may_start(&name));
        drop(first);
        assert!(other_copy_may_start(&name));
    }

    #[test]
    fn a_restarted_copy_waits_for_the_old_one() {
        let name = unused_name("restart");
        let first = SingleInstance::acquire(&name, Duration::ZERO).unwrap().unwrap();
        thread::scope(|scope| {
            let (started, wait_for_start) = mpsc::channel();
            let next = scope.spawn({
                let name = &name;
                move || {
                    started.send(()).unwrap();
                    SingleInstance::acquire(name, Duration::from_secs(60)).unwrap().is_some()
                }
            });
            wait_for_start.recv().unwrap();
            drop(first);
            assert!(next.join().unwrap());
        });
    }

    #[test]
    fn a_copy_that_runs_as_administrator_counts_too() {
        let name = unused_name("administrator");
        let _mutex = protected_mutex(&name);
        assert!(!other_copy_may_start(&name));
    }

    /// Everybody may look at it and wait for it, but nothing else.
    fn protected_mutex(name: &str) -> OwnedHandle {
        let (name, rights) = (wide(name), wide("D:(A;;0x120001;;;WD)"));
        let mut descriptor = ptr::null_mut();
        // SAFETY: the text ends with a zero, and the call only writes the address of the result.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                rights.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                ptr::null_mut(),
            )
        };
        assert_ne!(converted, FALSE, "{}", io::Error::last_os_error());
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: FALSE,
        };
        // SAFETY: the name, the attributes and the descriptor outlive the call. The descriptor is released once.
        let mutex = unsafe {
            let mutex = CreateMutexW(&raw const attributes, FALSE, name.as_ptr());
            LocalFree(descriptor);
            mutex
        };
        assert!(!mutex.is_null());
        // SAFETY: the handle is valid, and nobody else owns it.
        unsafe { OwnedHandle::from_raw_handle(mutex) }
    }

    #[test]
    fn a_crashed_copy_does_not_block_the_next_one() {
        let name = unused_name("crash");
        // The handle stays open, so that the mutex survives its owner.
        let handle = thread::scope(|scope| {
            let crash = || {
                let copy = SingleInstance::acquire(&name, Duration::ZERO).unwrap().unwrap();
                let handle = copy.mutex.try_clone().unwrap();
                std::mem::forget(copy);
                handle
            };
            scope.spawn(crash).join().unwrap()
        });
        assert!(other_copy_may_start(&name));
        drop(handle);
    }
}
