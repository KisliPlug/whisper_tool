//! `whisper-tool`: dictation, voice commands, screenshots and videos.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod launch;
mod microphone_list;
mod platform;
mod print;

#[cfg(unix)]
mod linux;
#[cfg(windows)]
mod windows;

// What differs between the systems has the same names in both modules, and in both crates.
#[cfg(unix)]
use linux as host;
#[cfg(unix)]
use tool_linux as system;
#[cfg(windows)]
use tool_windows as system;
#[cfg(windows)]
use windows as host;

use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use whisper_tool::cli::{self, Invocation};

use crate::launch::Place;
use crate::microphone_list::microphone_list;
use crate::print::{print, print_error};

const FAILURE: u8 = 1;
/// How long a copy may need to end after it has started its successor.
const RESTART_PATIENCE: Duration = Duration::from_secs(15);

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let code = match cli::parse(&arguments) {
        Invocation::Run { config, after_restart } => run(config.as_deref(), after_restart),
        Invocation::ListInputDevices { config } => list_input_devices(config.as_deref()),
        Invocation::Trigger(words) => {
            host::use_console();
            tool_linux::trigger::run_client(&words, &mut io::stdout(), &mut io::stderr())
        }
        Invocation::Message { text, exit_code } => {
            host::use_console();
            if exit_code == 0 {
                print(&text);
            } else {
                print_error(text.trim_end());
            }
            exit_code
        }
    };
    ExitCode::from(code)
}

fn run(config: Option<&Path>, after_restart: bool) -> u8 {
    let patience = after_restart.then_some(RESTART_PATIENCE);
    let result = Place::enter(config).and_then(|place| host::run(place, patience));
    result.unwrap_or_else(|reason| {
        host::report_failure(&reason);
        FAILURE
    })
}

fn list_input_devices(config: Option<&Path>) -> u8 {
    host::use_console();
    match Place::enter(config).and_then(|place| microphone_list(&place)) {
        Ok(table) => {
            print(&table);
            0
        }
        Err(reason) => {
            print_error(&reason);
            FAILURE
        }
    }
}
