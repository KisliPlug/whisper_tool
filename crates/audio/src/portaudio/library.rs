//! PortAudio as a whole: its life, its device list and its error texts.

use std::ffi::{CStr, c_char, c_int};
use std::rc::Rc;
use std::sync::Mutex;

use tool_core::audio_input::InputDevice;
use tool_core::mutex::lock;

use super::bindings::{self, PA_UNANTICIPATED_HOST_ERROR, PaDeviceInfo};
#[cfg(windows)]
use super::com::Com;
use super::fingerprint::microphone_fingerprint;
use crate::devices::DeviceRow;

/// PortAudio counts its users without protecting the count against several threads.
///
/// Its list of open streams is not protected either. A lock for it would have to be held while a driver opens
/// a microphone, and that is exactly when threads get stuck.
static USERS: Mutex<Users> = Mutex::new(Users { count: 0, fingerprint: String::new() });

/// What all users of PortAudio in this process share.
struct Users {
    count: usize,
    /// The microphones of the system when PortAudio read its device list.
    fingerprint: String,
}

impl Users {
    /// Only the first user makes PortAudio read the device list.
    fn add(&mut self, fingerprint: String) {
        if self.count == 0 {
            self.fingerprint = fingerprint;
        }
        self.count += 1;
    }

    /// PortAudio forgets its device list when the last user goes.
    fn remove(&mut self) {
        self.count -= 1;
    }

    /// Whether the only user would see other microphones if it went and came back.
    fn would_see_changes(&self, fingerprint: &str) -> bool {
        self.count == 1 && self.fingerprint != fingerprint
    }
}

/// One user of PortAudio, shared by everything that needs the device list.
///
/// It has to stay on one thread, because COM belongs to the thread that starts it.
pub(super) struct Library {
    /// Ends after PortAudio.
    #[cfg(windows)]
    _com: Com,
}

impl Library {
    pub(super) fn open() -> Result<Rc<Self>, String> {
        #[cfg(windows)]
        let com = Com::start();
        // Taken first, so that a microphone which appears in between counts as a change.
        let fingerprint = microphone_fingerprint();
        let mut users = lock(&USERS);
        // SAFETY: the lock keeps other threads out of `Pa_Initialize` and `Pa_Terminate`.
        let initialize = || unsafe { bindings::Pa_Initialize() };
        // ALSA and JACK report every device in their settings that this computer does not have.
        #[cfg(unix)]
        let code = tool_os::error_output::silence(initialize);
        #[cfg(not(unix))]
        let code = initialize();
        check("Error initializing PortAudio", code)?;
        users.add(fingerprint);
        Ok(Rc::new(Self {
            #[cfg(windows)]
            _com: com,
        }))
    }

    /// Whether opening the library again would show other microphones.
    pub(super) fn is_outdated(&self) -> bool {
        let fingerprint = microphone_fingerprint();
        lock(&USERS).would_see_changes(&fingerprint)
    }

    pub(super) fn input_devices(&self) -> Vec<InputDevice> {
        // SAFETY: the library is initialized while `self` exists.
        let (count, default) =
            unsafe { (bindings::Pa_GetDeviceCount(), bindings::Pa_GetDefaultInputDevice()) };
        let rows = (0..count).filter_map(|index| self.device_row(index, index == default));
        rows.filter_map(DeviceRow::into_input_device).collect()
    }

    /// The delay in seconds that the driver recommends for a recording without gaps.
    pub(super) fn suggested_latency(&self, device: c_int) -> f64 {
        self.device_info(device).map_or(0.0, |info| info.default_high_input_latency)
    }

    fn device_row(&self, index: c_int, is_default: bool) -> Option<DeviceRow> {
        let info = self.device_info(index)?;
        Some(DeviceRow {
            index: index.into(),
            // SAFETY: the name belongs to the device list, which exists as long as `self`.
            name: unsafe { owned_text(info.name) },
            host_api: host_api_name(info.host_api).unwrap_or_default(),
            max_input_channels: info.max_input_channels,
            default_sample_rate: info.default_sample_rate,
            is_default,
        })
    }

    fn device_info(&self, index: c_int) -> Option<&PaDeviceInfo> {
        // SAFETY: the pointer is null for a wrong index. Otherwise it leads into the device list, which
        // exists as long as `self`.
        unsafe { bindings::Pa_GetDeviceInfo(index).as_ref() }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let mut users = lock(&USERS);
        users.remove();
        // The only possible error is that the library has not been initialized.
        // SAFETY: exactly one `Pa_Initialize` belongs to `self`, and the lock keeps other threads out.
        unsafe { bindings::Pa_Terminate() };
    }
}

/// Turns a result code into an error that begins with `action`.
pub(super) fn check(action: &str, code: c_int) -> Result<(), String> {
    if code >= 0 {
        return Ok(());
    }
    // SAFETY: the texts of the error codes are constants.
    let text = unsafe { owned_text(bindings::Pa_GetErrorText(code)) };
    let cause = if code == PA_UNANTICIPATED_HOST_ERROR { driver_error() } else { String::new() };
    Err(format!("{action}: {text} [PaErrorCode {code}]{cause}"))
}

/// PortAudio keeps only the latest error of a driver: ask for it right after the call that failed.
fn driver_error() -> String {
    // SAFETY: the pointer leads to a static structure. Its text always ends with a zero, even if another
    // thread writes a new one.
    let (host_api_type, code, text) = unsafe {
        let Some(error) = bindings::Pa_GetLastHostErrorInfo().as_ref() else { return String::new() };
        (error.host_api_type, error.error_code, owned_text(error.error_text))
    };
    // SAFETY: a mere search in the list of host APIs. It answers with an error code when there is no list.
    let host_api = unsafe { bindings::Pa_HostApiTypeIdToHostApiIndex(host_api_type) };
    let host_api = host_api_name(host_api).unwrap_or_else(|| "<host API not found>".to_owned());
    format!(": '{text}' [{host_api} error {code}]")
}

fn host_api_name(host_api: c_int) -> Option<String> {
    // SAFETY: the pointer is null for a wrong index and before the initialization. Otherwise it leads into a
    // list that only the last user can free, and this thread is a user or about to become one.
    unsafe { bindings::Pa_GetHostApiInfo(host_api).as_ref().map(|info| owned_text(info.name)) }
}

/// # Safety
///
/// `text` is null or leads to a text that ends with a zero and exists during the call.
unsafe fn owned_text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: promised by the caller.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_counts_once_nobody_else_holds_the_old_list() {
        let mut users = Users { count: 0, fingerprint: String::new() };
        users.add("webcam".to_owned());
        assert!(!users.would_see_changes("webcam"));
        assert!(users.would_see_changes("webcam, headset"));

        // A thread that hangs in a driver holds the list.
        users.add("webcam, headset".to_owned());
        assert!(!users.would_see_changes("webcam, headset"));

        // Its end does not make the list any newer.
        users.remove();
        assert!(users.would_see_changes("webcam, headset"));

        users.remove();
        users.add("webcam, headset".to_owned());
        assert!(!users.would_see_changes("webcam, headset"));
    }

    #[test]
    fn errors_have_the_text_that_the_log_has_always_shown() {
        assert_eq!(check("Error opening InputStream", 0), Ok(()));
        assert_eq!(
            check("Error opening InputStream", -9985),
            Err("Error opening InputStream: Device unavailable [PaErrorCode -9985]".to_owned())
        );
        // No driver has failed in this process, and no test initializes the library.
        let unknown_cause = "Unanticipated host error [PaErrorCode -9999]: '' [<host API not found> error 0]";
        assert_eq!(
            check("Error starting stream", -9999),
            Err(format!("Error starting stream: {unknown_cause}"))
        );
    }
}
