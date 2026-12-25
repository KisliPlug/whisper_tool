use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

/// UTF-16 text with the terminating zero that the Windows API expects.
///
/// Paths go through unchanged, even when their names are not valid Unicode.
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The text before the first zero, or all of it when there is none.
///
/// Windows fills only the beginning of a field and promises nothing about the rest.
pub fn text_until_zero(units: &[u16]) -> String {
    let length = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..length])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_ends_the_text() {
        let field = [wide("Имя 🙂"), wide("left over")].concat();
        assert_eq!(text_until_zero(&field), "Имя 🙂");
        assert_eq!(text_until_zero(&[0]), "");
    }

    #[test]
    fn a_text_that_fills_its_field_has_no_zero() {
        let units: Vec<u16> = "full".encode_utf16().collect();
        assert_eq!(text_until_zero(&units), "full");
    }
}
