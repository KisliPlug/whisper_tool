//! Microphones through PortAudio. Only this module talks to the system.

mod bindings;
#[cfg(windows)]
mod com;
mod fingerprint;
mod library;
mod stream;

use std::ffi::c_int;
use std::rc::Rc;
use std::sync::Arc;

use tool_core::audio_input::InputDevice;

use self::bindings::PA_NO_DEVICE;
use self::library::Library;
use self::stream::Stream;
use crate::capture::Capture;
use crate::host::{AudioHost, InputStream};

/// Reads the device list. It takes long when a driver is slow.
pub(crate) fn connect() -> Result<Box<dyn AudioHost>, String> {
    let library = Library::open()?;
    let devices = library.input_devices();
    Ok(Box::new(PortAudio { library, devices }))
}

struct PortAudio {
    library: Rc<Library>,
    devices: Vec<InputDevice>,
}

impl AudioHost for PortAudio {
    fn input_devices(&self) -> &[InputDevice] {
        &self.devices
    }

    fn is_outdated(&self) -> bool {
        self.library.is_outdated()
    }

    fn open(
        &self,
        device: &InputDevice,
        sample_rate: u32,
        capture: Arc<Capture>,
    ) -> Result<Box<dyn InputStream>, String> {
        // PortAudio itself refuses the device that does not exist.
        let index = c_int::try_from(device.index).unwrap_or(PA_NO_DEVICE);
        let stream = Stream::open(Rc::clone(&self.library), index, sample_rate, capture)?;
        Ok(Box::new(stream))
    }
}
