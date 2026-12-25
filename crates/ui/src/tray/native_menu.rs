//! The menu in the form that Windows shows.

use std::{io, ptr};

use tool_os::windows::{check, wide};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DeleteMenu, DestroyMenu, HMENU, MF_BYPOSITION, MF_CHECKED, MF_ENABLED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, ModifyMenuW,
};

use super::menu::{MenuAction, MenuEntry};

/// Windows reports the number of the chosen item, and zero when nothing has been chosen.
const FIRST_MAIN_ITEM: usize = 1;
const FIRST_MICROPHONE_ITEM: usize = 1000;

/// The menu of the icon together with its submenu, the list of microphones.
pub(crate) struct NativeMenu {
    main: MenuPage,
    microphones: MenuPage,
}

impl NativeMenu {
    pub(crate) fn new(main: Vec<MenuEntry>, microphones: Vec<MenuEntry>) -> io::Result<Self> {
        let mut menu = Self {
            main: MenuPage::new(FIRST_MAIN_ITEM)?,
            microphones: MenuPage::new(FIRST_MICROPHONE_ITEM)?,
        };
        menu.main.fill(main, menu.microphones.handle)?;
        menu.set_microphones(microphones)?;
        Ok(menu)
    }

    pub(crate) fn handle(&self) -> HMENU {
        self.main.handle
    }

    pub(crate) fn is_microphone_list(&self, menu: HMENU) -> bool {
        menu == self.microphones.handle
    }

    pub(crate) fn action(&self, item: usize) -> Option<&MenuAction> {
        self.main.action(item).or_else(|| self.microphones.action(item))
    }

    /// Replaces the first item, which only informs.
    pub(crate) fn set_status_text(&self, text: &str) -> io::Result<()> {
        let flags = MF_BYPOSITION | MF_STRING | MF_GRAYED;
        let text = label(text);
        // SAFETY: the menu is ours, and the text ends with zero and lives until the call returns.
        check(unsafe { ModifyMenuW(self.main.handle, 0, flags, FIRST_MAIN_ITEM, text.as_ptr()) })
    }

    /// The user may be looking at the list.
    pub(crate) fn set_microphones(&mut self, entries: Vec<MenuEntry>) -> io::Result<()> {
        if entries == self.microphones.entries {
            return Ok(());
        }
        self.microphones.clear();
        self.microphones.fill(entries, ptr::null_mut())
    }
}

impl Drop for NativeMenu {
    fn drop(&mut self) {
        // SAFETY: the menu is ours, and its submenu disappears with it.
        unsafe { DestroyMenu(self.main.handle) };
    }
}

struct MenuPage {
    handle: HMENU,
    /// The numbers of the other items follow without a gap.
    first_item: usize,
    entries: Vec<MenuEntry>,
}

impl MenuPage {
    fn new(first_item: usize) -> io::Result<Self> {
        // SAFETY: the function has no arguments.
        let handle = unsafe { CreatePopupMenu() };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, first_item, entries: Vec::new() })
    }

    /// Adds the entries to an empty page. `submenu` belongs to the entry that opens one.
    fn fill(&mut self, entries: Vec<MenuEntry>, submenu: HMENU) -> io::Result<()> {
        self.entries = entries;
        for (item, entry) in (self.first_item..).zip(&self.entries) {
            let (flags, item, text) = match entry {
                MenuEntry::Separator => (MF_SEPARATOR, 0, ""),
                MenuEntry::Submenu { text } => (MF_POPUP, submenu as usize, text.as_str()),
                MenuEntry::Item { text, checked, action } => {
                    let mark = if *checked { MF_CHECKED } else { MF_UNCHECKED };
                    let state = if action.is_some() { MF_ENABLED } else { MF_GRAYED };
                    (MF_STRING | mark | state, item, text.as_str())
                }
            };
            let text = label(text);
            // SAFETY: the menu is ours, and the text ends with zero and lives until the call returns.
            check(unsafe { AppendMenuW(self.handle, flags, item, text.as_ptr()) })?;
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.entries.clear();
        // SAFETY: the menu is ours. The call fails as soon as there is no first item any more.
        while unsafe { DeleteMenu(self.handle, 0, MF_BYPOSITION) } != 0 {}
    }

    fn action(&self, item: usize) -> Option<&MenuAction> {
        self.entries.get(item.checked_sub(self.first_item)?)?.action()
    }
}

/// Windows takes a single `&` for the mark of a shortcut key and does not show it.
fn label(text: &str) -> Vec<u16> {
    wide(text.replace('&', "&&"))
}

#[cfg(test)]
mod tests {
    use tool_core::tray::TrayCommand;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenuItemID, GetSubMenu};

    use super::*;
    use crate::inspection::menu_items;

    fn entry(text: &str, checked: bool, action: Option<MenuAction>) -> MenuEntry {
        MenuEntry::Item { text: text.to_owned(), checked, action }
    }

    fn menu() -> NativeMenu {
        let main = vec![
            entry("Status: starting", false, None),
            MenuEntry::Separator,
            MenuEntry::Submenu { text: "Microphone".to_owned() },
            entry("Stop", false, Some(MenuAction::Send(TrayCommand::Stop))),
        ];
        NativeMenu::new(main, vec![entry("Loading...", false, None)]).unwrap()
    }

    #[test]
    fn numbers_lead_to_actions() {
        let menu = menu();
        // SAFETY: the menu exists.
        let number = |position| unsafe { GetMenuItemID(menu.handle(), position) as usize };
        assert_eq!(menu.action(number(3)), Some(&MenuAction::Send(TrayCommand::Stop)));
        assert_eq!(menu.action(number(0)), None);
        assert_eq!((menu.action(0), menu.action(5), menu.action(usize::MAX)), (None, None, None));
    }

    #[test]
    fn the_status_is_replaced_in_place() {
        let menu = menu();
        menu.set_status_text("Status: Whisper: failed").unwrap();
        let items = menu_items(menu.handle());
        assert_eq!(items.len(), 4);
        assert_eq!(items[0], ("Status: Whisper: failed".to_owned(), MF_GRAYED));
    }

    #[test]
    fn a_new_list_of_microphones_replaces_the_old_one() {
        let mut menu = menu();
        // SAFETY: the menu exists.
        let list = unsafe { GetSubMenu(menu.handle(), 2) };
        assert!(menu.is_microphone_list(list) && !menu.is_microphone_list(menu.handle()));
        assert_eq!(menu_items(list), [("Loading...".to_owned(), MF_GRAYED)]);

        let refresh = MenuAction::Send(TrayCommand::RefreshMicrophones);
        let first = entry("Mic & Line", true, Some(refresh.clone()));
        menu.set_microphones(vec![first, MenuEntry::Separator, entry("B", false, None)]).unwrap();
        let expected = [
            ("Mic && Line".to_owned(), MF_CHECKED),
            (String::new(), MF_SEPARATOR | MF_GRAYED),
            ("B".to_owned(), MF_GRAYED),
        ];
        assert_eq!(menu_items(list), expected);
        assert_eq!(menu.action(FIRST_MICROPHONE_ITEM), Some(&refresh));
    }
}
