//! Notices that microphones have come or gone, because PortAudio itself never looks again.

/// A text that changes when a microphone comes or goes, or when another one becomes the default.
///
/// It takes much less time than a new device list, so it can be compared before every opening.
#[cfg(windows)]
pub(super) fn microphone_fingerprint() -> String {
    use windows_sys::Win32::Media::Audio::waveInGetNumDevs;

    // SAFETY: a question without arguments.
    let count = unsafe { waveInGetNumDevs() };
    fingerprint_of(default_microphone(), (0..count).map(microphone_name))
}

/// `default` is the position of the default microphone in the list of the names.
#[cfg(any(windows, test))]
fn fingerprint_of(default: u32, names: impl IntoIterator<Item = String>) -> String {
    let mut fingerprint = format!("default {default}");
    for name in names {
        fingerprint.push('\n');
        fingerprint.push_str(&name);
    }
    fingerprint
}

/// Without ALSA there is no such file, and no microphone either.
#[cfg(not(windows))]
pub(super) fn microphone_fingerprint() -> String {
    std::fs::read_to_string("/proc/asound/cards").unwrap_or_default()
}

/// The microphone that the user has chosen in the system settings, `u32::MAX` for none.
#[cfg(windows)]
fn default_microphone() -> u32 {
    use windows_sys::Win32::Media::Audio::{WAVE_MAPPER, waveInMessage};

    /// `DRVM_MAPPER_PREFERRED_GET` of `mmddk.h`.
    const PREFERRED_DEVICE: u32 = 0x2015;
    let every_device = std::ptr::without_provenance_mut(WAVE_MAPPER as usize);
    let mut device = WAVE_MAPPER;
    let mut flags = 0_u32;
    // SAFETY: this message writes one `u32` to each of the two addresses, or nothing at all.
    unsafe {
        waveInMessage(
            every_device,
            PREFERRED_DEVICE,
            (&raw mut device).expose_provenance(),
            (&raw mut flags).expose_provenance(),
        )
    };
    device
}

/// Empty for a microphone that disappears at this very moment.
#[cfg(windows)]
fn microphone_name(index: u32) -> String {
    use tool_os::windows::text_until_zero;
    use windows_sys::Win32::Media::Audio::{WAVEINCAPSW, waveInGetDevCapsW};

    let mut capabilities = WAVEINCAPSW::default();
    // SAFETY: the structure may be written and has the size that is passed.
    unsafe { waveInGetDevCapsW(index as usize, &raw mut capabilities, size_of::<WAVEINCAPSW>() as u32) };
    let name = capabilities.szPname;
    text_until_zero(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fingerprint(default: u32, names: &[&str]) -> String {
        fingerprint_of(default, names.iter().map(|name| (*name).to_owned()))
    }

    #[test]
    fn the_text_changes_with_the_microphones_and_with_the_default() {
        let before = fingerprint(0, &["Built-in", "Webcam"]);
        assert_eq!(fingerprint(0, &["Built-in", "Webcam"]), before, "nothing has happened");
        let changes = [
            ("one has come", fingerprint(0, &["Built-in", "Webcam", "Headset"])),
            ("one without a name has come", fingerprint(0, &["Built-in", "Webcam", ""])),
            ("one has gone", fingerprint(0, &["Built-in"])),
            ("one has been replaced", fingerprint(0, &["Built-in", "Headset"])),
            ("another one is the default", fingerprint(1, &["Built-in", "Webcam"])),
            ("none is the default", fingerprint(u32::MAX, &["Built-in", "Webcam"])),
            ("all have gone", fingerprint(u32::MAX, &[])),
        ];
        for (change, after) in changes {
            assert_ne!(after, before, "{change}");
        }
    }
}
