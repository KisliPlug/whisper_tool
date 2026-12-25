//! What this crate needs from the audio system. The tests put a script in its place.

use std::sync::Arc;

use tool_core::audio_input::InputDevice;

use crate::capture::Capture;

/// A connection to the audio system. It knows the microphones that existed when it was made.
///
/// Every call can take as long as a driver likes. The errors are texts for the log and for the user.
pub(crate) trait AudioHost {
    fn input_devices(&self) -> &[InputDevice];

    /// Whether microphones have come or gone since then.
    ///
    /// Only a new connection sees that, and only if this one has ended before.
    fn is_outdated(&self) -> bool;

    /// The stream delivers one channel to `capture`.
    fn open(
        &self,
        device: &InputDevice,
        sample_rate: u32,
        capture: Arc<Capture>,
    ) -> Result<Box<dyn InputStream>, String>;
}

/// An open microphone. It delivers sound between `start` and `stop`.
pub(crate) trait InputStream {
    fn start(&mut self) -> Result<(), String>;

    /// Turns to `false` by itself when the driver gives up.
    fn is_active(&self) -> bool;

    fn stop(&mut self) -> Result<(), String>;

    fn close(self: Box<Self>) -> Result<(), String>;
}

pub(crate) type Connect = Arc<dyn Fn() -> Result<Box<dyn AudioHost>, String> + Send + Sync>;
