//! The icon in the notification area and its menu.

use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayStatus {
    Starting,
    Running {
        process_id: u32,
    },
    Stopping,
    /// The user has to do something, for example choose `Restart Whisper`.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalloonKind {
    Info,
    Warning,
    Error,
}

/// What the user has chosen in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    ChooseMicrophone(MicrophoneChoice),
    RefreshMicrophones,
    Restart,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MicrophoneChoice {
    /// Whatever the system uses at the moment.
    SystemDefault,
    /// The microphone of `config.yaml`.
    FromConfig,
    /// A name out of the menu, or the text that somebody has written into the override file.
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicrophoneMenu {
    pub devices: Vec<MicrophoneName>,
    /// When the devices were read. `None` as long as that has not worked.
    pub listed_at: Option<Instant>,
    pub active: MicrophoneChoice,
    /// The value in `config.yaml`. `None` when the system default is configured.
    pub configured: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicrophoneName {
    pub name: String,
    pub is_default: bool,
}

/// None of the calls makes the caller wait.
pub trait Tray: Send + Sync {
    fn set_status(&self, status: TrayStatus);

    fn balloon(&self, title: &str, text: &str, kind: BalloonKind);

    fn set_microphones(&self, menu: MicrophoneMenu);
}
