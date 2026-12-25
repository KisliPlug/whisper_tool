//! Starting, running and stopping everything in the right order.
//!
//! One thread decides what happens: [`Runtime::run`] takes one message after the other out of its [`Inbox`]
//! and waits for nothing else. Whatever takes time runs on a thread of its own and answers with a message.
//!
//! The services come from a [`Platform`], threads and time from a [`Scheduler`]. Both can be replaced.

mod engine_news;
mod focus_lock;
mod keys;
mod message;
mod microphone;
mod panic_log;
pub mod platform;
mod running;
mod scheduler;
mod services;
mod session_thread;
mod start;
mod stop;
mod stop_file;
mod voice;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use tool_core::config::Settings;
use tool_core::recording_indicator::RecordingIndicator;
use tool_core::stop_switch::StopSwitch;
use tool_core::tray::Tray;

use crate::console::BannerFacts;
use crate::dictation::Feedback;
use message::Message;
use platform::{Platform, ProgramLog};

pub use message::{Inbox, Requests, StopReason, inbox};
pub use panic_log::log_panics;
pub use scheduler::{Job, RepeatedJob, Scheduler, SystemScheduler};
pub use session_thread::Runtime;

/// What exists before the runtime. The popups, the sign for a recording and the tray icon belong to the
/// thread with the windows.
pub struct Parts {
    pub program: ProgramFacts,
    /// An error is reported like every other failure of the start. It is a text for the user.
    pub settings: Result<Settings, String>,
    /// Whoever creates this file ends the program.
    pub stop_file: PathBuf,
    pub feedback: Feedback,
    pub program_log: Arc<dyn ProgramLog>,
    pub indicator: Arc<dyn RecordingIndicator>,
    pub tray: Arc<dyn Tray>,
    pub show_banner: BannerCall,
    pub platform: Arc<dyn Platform>,
    pub scheduler: Arc<dyn Scheduler>,
}

/// Prints the overview when the program is ready.
pub type BannerCall = Box<dyn FnOnce(&BannerFacts<'_>) + Send>;

pub struct ProgramFacts {
    pub version: String,
    /// Name and version of the operating system.
    pub system: String,
    /// `windows` or `linux`.
    pub backend: String,
    /// The command line, beginning with the program itself.
    pub arguments: Vec<String>,
    pub process_id: u32,
    /// The user has chosen `Restart Whisper`, so this is not the first start.
    pub is_restarted: bool,
    pub after_failed_start: AfterFailedStart,
}

/// What the program does when it cannot work, for example because of a mistake in `config.yaml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterFailedStart {
    /// The tray icon turns red and stays, until the user chooses to stop or to restart.
    Wait,
    /// For systems without a tray icon.
    Exit,
}

/// What every part of the runtime works with.
#[derive(Clone)]
struct Context {
    platform: Arc<dyn Platform>,
    feedback: Feedback,
    program_log: Arc<dyn ProgramLog>,
    indicator: Arc<dyn RecordingIndicator>,
    tray: Arc<dyn Tray>,
    scheduler: Arc<dyn Scheduler>,
    /// Lead to the session thread.
    messages: Sender<Message>,
    /// Is used when the program begins to end. After that nobody wants to hear how unfinished work goes on.
    stopping: StopSwitch,
}
