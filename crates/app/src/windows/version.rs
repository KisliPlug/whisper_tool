//! The version of Windows, for the log.

use windows_sys::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};

/// For example `Windows-10.0.26300`. Windows 11 still calls itself 10.0.
pub(crate) fn system_name() -> String {
    // The manifest of the program names the versions that it knows. For others, Windows tells an older one.
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..OSVERSIONINFOW::default()
    };
    // SAFETY: the structure is writable and says how large it is.
    if unsafe { GetVersionExW(&mut version) } == 0 {
        return "Windows".to_owned();
    }
    format!("Windows-{}.{}.{}", version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_contains_the_build() {
        let name = system_name();
        let numbers = name.strip_prefix("Windows-").expect("Windows tells its version");
        assert_eq!(numbers.split('.').filter(|part| part.parse::<u32>().is_ok()).count(), 3, "{name}");
    }
}
