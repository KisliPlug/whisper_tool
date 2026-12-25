//! What happens on every system between the command line and the runtime.

use std::env;
use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::clock::WallClock;
use tool_core::config::{self, Settings};
use tool_core::cue::CuePlayer;
use tool_core::input_level::InputLevel;
use tool_core::notification::Notifier;
use tool_core::recording_indicator::RecordingIndicator;
use tool_core::tray::Tray;
use tool_os::{SystemClock, error_text};
use whisper_tool::console::{BannerFacts, Console, banner, enable_colors};
use whisper_tool::dictation::Feedback;
use whisper_tool::folders::Folders;
use whisper_tool::output_folder;
use whisper_tool::runtime::platform::ProgramLog;
use whisper_tool::runtime::{AfterFailedStart, Parts, ProgramFacts, SystemScheduler, log_panics};

use crate::host::{Desktop, system_name};
use crate::platform::{Channels, SystemPlatform};
use crate::print::print;

/// Puts the reason of the system behind what has not worked.
pub(crate) fn failed(what: impl Display) -> impl FnOnce(io::Error) -> String {
    move |error| format!("{what}: {}", error_text(&error))
}

/// Where this copy of the program is at home.
pub(crate) struct Place {
    pub(crate) folders: Folders,
    pub(crate) config: PathBuf,
}

impl Place {
    /// `config` is the path from the command line. It belongs to the folder of whoever has typed it.
    ///
    /// From here on, relative paths belong to the installation: those in `config.yaml` have always meant that.
    pub(crate) fn enter(config: Option<&Path>) -> Result<Self, String> {
        let program = env::current_exe().map_err(failed("The folder of the program cannot be found"))?;
        let folders = Folders::find(&program, |name| env::var_os(name));
        let config = folders.config(config).map_err(failed("The path after --config cannot be used"))?;
        let installation = &folders.installation;
        env::set_current_dir(installation)
            .map_err(failed(format_args!("{} cannot be opened", installation.display())))?;
        Ok(Self { folders, config })
    }

    pub(crate) fn settings(&self) -> Result<Settings, String> {
        config::load(&self.config).map_err(|error| error.to_string())
    }
}

/// What the program knows about its task before it shows anything.
pub(crate) struct Task {
    place: Place,
    /// An error keeps the program from working, but the user gets to see it like any other.
    settings: Result<Settings, String>,
    pub(crate) log: Arc<dyn ActivityLog>,
    pub(crate) program_log: Arc<dyn ProgramLog>,
    clock: Arc<dyn WallClock>,
    pub(crate) level: Arc<InputLevel>,
    /// Whether the copy before this one has started it.
    is_restarted: bool,
}

/// What the user sees and hears.
pub(crate) struct Surface {
    pub(crate) notifier: Arc<dyn Notifier>,
    pub(crate) cues: Arc<dyn CuePlayer>,
    pub(crate) indicator: Arc<dyn RecordingIndicator>,
    pub(crate) tray: Arc<dyn Tray>,
}

impl Task {
    pub(crate) fn new(place: Place, program_log: Arc<dyn ProgramLog>, is_restarted: bool) -> Self {
        let clock: Arc<dyn WallClock> = Arc::new(SystemClock);
        let (settings, log) =
            output_folder::open_activity_log(place.settings(), Arc::clone(&clock), &program_log);
        log_panics(Arc::clone(&log));
        Self { place, settings, log, program_log, clock, level: Arc::default(), is_restarted }
    }

    /// The folder for screenshots, videos and `activity.log`.
    #[cfg(windows)]
    pub(crate) fn output_folder(&self) -> PathBuf {
        output_folder::path(&self.settings)
    }

    #[cfg(windows)]
    pub(crate) fn activity_log(&self) -> PathBuf {
        output_folder::activity_log(&self.settings)
    }

    pub(crate) fn into_parts(
        self,
        surface: Surface,
        desktop: Desktop,
        after_failed_start: AfterFailedStart,
    ) -> Parts {
        let Self { place, settings, log, program_log, clock, level, is_restarted } = self;
        let Surface { notifier, cues, indicator, tray } = surface;
        let colored = enable_colors();
        let console = Arc::new(Console::new(Arc::clone(&clock), colored));
        let feedback = Feedback {
            log: Arc::clone(&log),
            console,
            notifier: Arc::clone(&notifier),
            cues: Arc::clone(&cues),
        };
        let channels = Channels { log: Arc::clone(&log), notifier, cues, clock, level };
        Parts {
            program: program_facts(is_restarted, after_failed_start),
            settings,
            stop_file: place.folders.stop_file.clone(),
            feedback,
            program_log,
            indicator,
            tray,
            show_banner: Box::new(move |facts: &BannerFacts<'_>| print(&banner(facts, colored))),
            platform: Arc::new(SystemPlatform::new(place, channels, desktop)),
            scheduler: Arc::new(SystemScheduler::new(log)),
        }
    }
}

fn program_facts(is_restarted: bool, after_failed_start: AfterFailedStart) -> ProgramFacts {
    ProgramFacts {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        system: system_name(),
        backend: env::consts::OS.to_owned(),
        arguments: env::args_os().map(|argument| argument.to_string_lossy().into_owned()).collect(),
        process_id: process::id(),
        is_restarted,
        after_failed_start,
    }
}
