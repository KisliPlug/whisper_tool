//! The clipboard functions of Windows.

use std::ffi::c_void;
use std::{io, ptr};

use tool_os::windows::check;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CLIPBOARD_FORMAT;
use windows_sys::core::BOOL;

use super::writer::{ClipboardCalls, GlobalMemory};
use crate::system_calls::SystemCalls;

/// For functions that answer with null when they have failed.
fn check_pointer(answer: *mut c_void) -> io::Result<()> {
    check(BOOL::from(!answer.is_null()))
}

impl ClipboardCalls for SystemCalls {
    fn allocate(&self, size: usize) -> io::Result<GlobalMemory> {
        // SAFETY: the call has no preconditions.
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, size) };
        check_pointer(handle)?;
        Ok(GlobalMemory { handle, size })
    }

    fn fill(&self, memory: &GlobalMemory, content: &[u8]) -> io::Result<()> {
        assert!(content.len() <= memory.size, "the memory is allocated for this content");
        // SAFETY: the handle comes from `allocate`. The memory stays at its address while it is locked, and
        // it is large enough.
        unsafe {
            let address = GlobalLock(memory.handle);
            check_pointer(address)?;
            ptr::copy_nonoverlapping(content.as_ptr(), address.cast(), content.len());
            GlobalUnlock(memory.handle);
        }
        Ok(())
    }

    fn free(&self, memory: GlobalMemory) {
        // SAFETY: the memory still belongs to this program, and nobody can use the handle afterwards.
        unsafe { GlobalFree(memory.handle) };
    }

    fn open(&self) -> io::Result<()> {
        // No owner, because the thread that inserts text must not have a window.
        // SAFETY: a null handle is allowed.
        check(unsafe { OpenClipboard(ptr::null_mut()) })
    }

    fn empty(&self) -> io::Result<()> {
        // SAFETY: the call fails when the clipboard is not open.
        check(unsafe { EmptyClipboard() })
    }

    fn hand_over(&self, format: CLIPBOARD_FORMAT, memory: &GlobalMemory) -> io::Result<()> {
        // SAFETY: the memory is movable and not locked, as the clipboard demands.
        check_pointer(unsafe { SetClipboardData(format.into(), memory.handle) })
    }

    fn close(&self) {
        // SAFETY: the call fails when the clipboard is not open.
        unsafe { CloseClipboard() };
    }
}
