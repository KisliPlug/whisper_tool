//! The setting behind the focus lock.

use std::ffi::c_void;
use std::ptr;

use windows_sys::Win32::Foundation::SetLastError;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETFOREGROUNDLOCKTIMEOUT, SPI_SETFOREGROUNDLOCKTIMEOUT, SPIF_SENDCHANGE, SystemParametersInfoW,
};

use super::LockTimeout;
use crate::keyboard::tap_alt;
use crate::system_calls::{SystemCalls, last_error};

impl LockTimeout for SystemCalls {
    fn read(&self) -> Result<u32, u32> {
        const NO_FLAGS: u32 = 0;
        let mut timeout = 0_u32;
        // SAFETY: the call writes one number of this size to the address.
        unsafe {
            system_parameter(SPI_GETFOREGROUNDLOCKTIMEOUT, ptr::from_mut(&mut timeout).cast(), NO_FLAGS)
        }?;
        Ok(timeout)
    }

    fn write(&self, timeout: u32) -> Result<(), u32> {
        // The call takes the number itself in place of an address. Without `SPIF_UPDATEINIFILE` the
        // change ends when the user logs off, whatever happens to this program.
        let value = ptr::without_provenance_mut(timeout as usize);
        // SAFETY: the value is not used as an address.
        unsafe { system_parameter(SPI_SETFOREGROUNDLOCKTIMEOUT, value, SPIF_SENDCHANGE) }
    }

    fn simulate_input(&self) {
        tap_alt(self);
    }
}

/// # Safety
///
/// `value` has to be what the documentation of `action` asks for.
unsafe fn system_parameter(action: u32, value: *mut c_void, flags: u32) -> Result<(), u32> {
    // SAFETY: the first call has no preconditions. The caller answers for the second one.
    let succeeded = unsafe {
        // Windows can refuse a change without giving a reason. An older error must not pass for one.
        SetLastError(0);
        SystemParametersInfoW(action, 0, value, flags) != 0
    };
    if succeeded { Ok(()) } else { Err(last_error()) }
}
