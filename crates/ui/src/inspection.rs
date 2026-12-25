//! What tests find out about windows, menus and texts.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMenuItemCount, GetMenuState, GetMenuStringW, HMENU, IsWindow, MF_BYPOSITION, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR,
};

pub(crate) fn exists(window: HWND) -> bool {
    // SAFETY: the function accepts every handle.
    unsafe { IsWindow(window) != 0 }
}

/// Text and `MF_` flags of every item. Windows counts separators among the greyed items.
pub(crate) fn menu_items(menu: HMENU) -> Vec<(String, u32)> {
    // SAFETY: the function refuses handles that are not menus.
    let count = unsafe { GetMenuItemCount(menu) };
    let count = u32::try_from(count).expect("a menu");
    // SAFETY: the menu exists, and pointer and length describe `text`.
    let item = |position| unsafe {
        let mut text = [0; 100];
        GetMenuStringW(menu, position, text.as_mut_ptr(), text.len() as i32, MF_BYPOSITION);
        let state = GetMenuState(menu, position, MF_BYPOSITION);
        (field_text(&text), state & (MF_GRAYED | MF_CHECKED | MF_SEPARATOR))
    };
    (0..count).map(item).collect()
}

/// # Panics
///
/// When the text does not end with zero or when a character has been cut in two.
pub(crate) fn field_text(field: &[u16]) -> String {
    let end = field.iter().position(|unit| *unit == 0).expect("no zero at the end");
    String::from_utf16(&field[..end]).expect("half a character")
}
