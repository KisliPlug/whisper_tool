//! What the clipboard stores, byte by byte.

use windows_sys::Win32::Foundation::TRUE;
use windows_sys::Win32::UI::Shell::DROPFILES;

/// `CF_UNICODETEXT`: UTF-16 and a zero. Readers stop at the first zero, even if the text goes on.
pub(super) fn text(text: &str) -> Vec<u8> {
    bytes(text.encode_utf16().chain([0]))
}

/// `CF_HDROP`: a header, all names and one more zero. Every name has to end with a zero.
pub(super) fn files(names: impl IntoIterator<Item = Vec<u16>>) -> Vec<u8> {
    // The rest of the header says where files have been dropped, which has no meaning here.
    let header = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: TRUE, ..DROPFILES::default() };
    let mut payload = [
        header.pFiles.to_le_bytes(),
        header.pt.x.to_le_bytes(),
        header.pt.y.to_le_bytes(),
        header.fNC.to_le_bytes(),
        header.fWide.to_le_bytes(),
    ]
    .concat();
    payload.extend(bytes(names.into_iter().flatten().chain([0])));
    payload
}

fn bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.flat_map(u16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use serde_json::json;
    use tool_os::windows::wide;

    use super::*;
    use crate::recorded_system::{hexadecimal, load};

    #[test]
    fn header_has_the_recorded_layout() {
        let layout = json!({"size": size_of::<DROPFILES>(), "offsets": {
            "pFiles": offset_of!(DROPFILES, pFiles),
            "pt": offset_of!(DROPFILES, pt),
            "fNC": offset_of!(DROPFILES, fNC),
            "fWide": offset_of!(DROPFILES, fWide),
        }});
        let recorded = load("struct_layouts").into_iter().find(|case| case.input == "DropFiles").unwrap();
        assert_eq!(layout, recorded.output);
    }

    #[test]
    fn payload_matches_recorded_bytes() {
        for case in load("hdrop_payload") {
            let names = case.input.as_array().unwrap().iter().map(|name| wide(name.as_str().unwrap()));
            let payload = files(names);
            assert_eq!(payload.len(), case.output["length"], "case {}", case.index);
            assert_eq!(hexadecimal(&payload), case.output["hex"], "case {}", case.index);
        }
    }
}
