//! Private messages of the control window.

use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;

/// Commands wait in the queue.
pub(crate) const WAKE_UP: u32 = WM_APP;
/// The user has done something with the icon.
pub(crate) const ICON_EVENT: u32 = WM_APP + 1;
