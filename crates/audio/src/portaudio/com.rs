//! COM, without which WASAPI opens no microphone.

use std::marker::PhantomData;
use std::ptr;

use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

/// COM on the current thread, as long as this value exists.
///
/// PortAudio starts it only for its first user. When that thread hangs, the next one has to do it alone.
pub(super) struct Com {
    /// Windows refuses when the thread has COM already, in another mode. Then there is nothing to end.
    is_started: bool,
    /// Keeps the value on its thread.
    _thread: PhantomData<*const ()>,
}

impl Com {
    pub(super) fn start() -> Self {
        // SAFETY: the pointer has to be null. `drop` undoes the call on the same thread.
        let result = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        Self { is_started: result >= 0, _thread: PhantomData }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.is_started {
            // SAFETY: belongs to the successful call in `start`.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Com::CoGetApartmentType;

    use super::*;

    fn thread_has_com() -> bool {
        let (mut kind, mut qualifier) = (0, 0);
        // SAFETY: both numbers may be written.
        unsafe { CoGetApartmentType(&raw mut kind, &raw mut qualifier) >= 0 }
    }

    #[test]
    fn com_ends_with_its_last_user() {
        assert!(!thread_has_com());
        let first = Com::start();
        let second = Com::start();
        drop(first);
        assert!(thread_has_com());
        drop(second);
        assert!(!thread_has_com());
    }
}
