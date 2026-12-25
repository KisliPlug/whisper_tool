//! The program on Windows: one copy with a tray icon and without a console.

mod desktop;
mod failure;
mod output;
mod single_instance;
mod version;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tool_core::cue::CuePlayer;
use tool_os::windows::suppress_error_dialogs;
use tool_os::{SystemClock, error_text};
use tool_ui::{TrayPaths, Ui, UiOptions, UiThread};
use tool_windows::CueThread;
use whisper_tool::log_file::TrayLog;
use whisper_tool::runtime::{self, AfterFailedStart, Requests, Runtime, StopReason};

use crate::FAILURE;
use crate::launch::{Place, Surface, Task, failed};
use single_instance::SingleInstance;

pub(crate) use desktop::Desktop;
pub(crate) use failure::report_failure;
pub(crate) use output::use_console;
pub(crate) use version::system_name;

/// The files in the log folder.
struct LogFiles {
    folder: PathBuf,
    program: PathBuf,
    output: PathBuf,
    errors: PathBuf,
}

/// `patience` is set when the copy that has started this one may still be running. Returns the exit code.
///
/// The windows need this thread. The runtime gets one of its own.
pub(crate) fn run(place: Place, patience: Option<Duration>) -> Result<u8, String> {
    suppress_error_dialogs();
    let files = LogFiles::in_folder(place.folders.logs.clone());
    let program_log = TrayLog::create(&files.program, Arc::new(SystemClock))
        .map_err(failed(format_args!("{} cannot be written", files.program.display())))?;
    program_log.line(&beginning(&place));
    let instance = SingleInstance::acquire(single_instance::NAME, patience.unwrap_or_default())
        .map_err(failed("Windows does not tell whether another copy is running"))?;
    let Some(_instance) = instance else {
        program_log.line("Another tray instance is already running -> exiting.");
        return Ok(0);
    };
    output::use_log_files(&files.output, &files.errors).map_err(failed("The log files cannot be written"))?;

    let task = Task::new(place, Arc::new(program_log), patience.is_some());
    let (requests, inbox) = runtime::inbox();
    let ui_thread =
        user_interface(&task, files, requests.clone()).map_err(failed("The tray icon cannot be shown"))?;
    let ui = ui_thread.handle();
    let cues = CueThread::start().map_err(failed("The thread for the sounds cannot start"))?;
    let program_log = Arc::clone(&task.program_log);
    let parts = task.into_parts(surface(&ui, Arc::new(cues)), Desktop, AfterFailedStart::Wait);
    let work = move || {
        let _close = CloseUi(ui);
        Runtime::start(parts, inbox).run()
    };
    let runtime = thread::Builder::new()
        .name("runtime".to_owned())
        .spawn(work)
        .map_err(failed("The main thread cannot start"))?;

    if let Err(error) = ui_thread.run() {
        program_log.line(&format!("FATAL: the windows do not work any more: {}", error_text(&error)));
        requests.stop(StopReason::WindowsFailed);
    }
    // The report of a panic is in the logs already.
    Ok(runtime.join().unwrap_or(FAILURE))
}

/// The first line of every start. It tells why settings from an unexpected file are in use.
fn beginning(place: &Place) -> String {
    let (root, config) = (place.folders.installation.display(), place.config.display());
    format!("=== Whisper starting (root={root}, config={config}) ===")
}

fn user_interface(task: &Task, files: LogFiles, requests: Requests) -> std::io::Result<UiThread> {
    UiThread::new(UiOptions {
        level: Arc::clone(&task.level),
        paths: TrayPaths {
            logs_folder: files.folder,
            activity_log: task.activity_log(),
            output_folder: task.output_folder(),
            stdout_log: files.output,
            stderr_log: files.errors,
            tray_log: files.program,
        },
        on_command: Box::new(move |command| requests.tray(command)),
    })
}

fn surface(ui: &Ui, cues: Arc<dyn CuePlayer>) -> Surface {
    let ui = Arc::new(ui.clone());
    Surface { notifier: Arc::<Ui>::clone(&ui), cues, indicator: Arc::<Ui>::clone(&ui), tray: ui }
}

impl LogFiles {
    fn in_folder(folder: PathBuf) -> Self {
        Self {
            program: folder.join("whisper-tray.log"),
            output: folder.join("whisper.log"),
            errors: folder.join("whisper.err.log"),
            folder,
        }
    }
}

/// Lets the windows go with the runtime, also after a panic.
struct CloseUi(Ui);

impl Drop for CloseUi {
    fn drop(&mut self) {
        self.0.quit();
    }
}
