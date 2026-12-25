//! The settings of Windows for the internet.

use std::ptr;

use tool_os::windows::{text_until_zero, wide};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// `None` when there is no such number.
pub(super) fn number(name: &str) -> Option<u32> {
    let mut value = [0; size_of::<u32>()];
    read(name, RRF_RT_REG_DWORD, &mut value)?;
    Some(u32::from_ne_bytes(value))
}

/// `None` when there is no such text.
pub(super) fn text(name: &str) -> Option<String> {
    let mut value = vec![0; read(name, RRF_RT_REG_SZ, &mut [])?];
    let size = read(name, RRF_RT_REG_SZ, &mut value)?;
    let (units, _) = value[..size].as_chunks();
    let units: Vec<_> = units.iter().copied().map(u16::from_ne_bytes).collect();
    Some(text_until_zero(&units))
}

/// Returns the size of the value, and copies it if there is a place for it. `None` when there is no such value
/// or it does not fit.
fn read(name: &str, kind: REG_ROUTINE_FLAGS, place: &mut [u8]) -> Option<usize> {
    let mut size = u32::try_from(place.len()).ok()?;
    let target = if place.is_empty() { ptr::null_mut() } else { place.as_mut_ptr().cast() };
    // SAFETY: both texts end with a zero, and the place is as large as `size` says.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(KEY).as_ptr(),
            wide(name).as_ptr(),
            kind,
            ptr::null_mut(),
            target,
            &raw mut size,
        )
    };
    (result == ERROR_SUCCESS).then_some(size as usize)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// The lines look like this: `    ProxyEnable    REG_DWORD    0x0`.
    #[test]
    fn the_values_are_those_that_windows_prints() {
        let output = Command::new("reg").args(["query", &format!(r"HKCU\{KEY}")]).output().unwrap();
        let output = String::from_utf8_lossy(&output.stdout);
        let mut compared = 0;
        for line in output.lines().filter_map(|line| line.strip_prefix("    ")) {
            let fields: Vec<_> = line.splitn(3, "    ").collect();
            match fields[..] {
                [name, "REG_DWORD", value] => {
                    let value = u32::from_str_radix(value.trim_start_matches("0x"), 16).unwrap();
                    assert_eq!(number(name), Some(value), "{name}");
                    assert_eq!(text(name), None, "{name}");
                }
                [name, "REG_SZ", value] if value.is_ascii() => {
                    assert_eq!(text(name).as_deref(), Some(value), "{name}");
                    assert_eq!(number(name), None, "{name}");
                }
                _ => continue,
            }
            compared += 1;
        }
        assert!(compared > 0, "{output}");
        assert_eq!(number("there is no such value"), None);
        assert_eq!(text("there is no such value"), None);
    }
}
