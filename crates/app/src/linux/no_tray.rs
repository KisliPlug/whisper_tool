//! The place of the tray icon, which this system does not have yet.

use tool_core::tray::{BalloonKind, MicrophoneMenu, Tray, TrayStatus};

/// Shows nothing. The notifications and the log tell what happens.
pub(super) struct NoTray;

impl Tray for NoTray {
    fn set_status(&self, _: TrayStatus) {}

    fn balloon(&self, _: &str, _: &str, _: BalloonKind) {}

    fn set_microphones(&self, _: MicrophoneMenu) {}
}
