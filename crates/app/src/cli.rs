//! Which mode the program runs in.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::Parser;

/// The option with which the program starts its own successor. The help does not mention it.
const AFTER_RESTART: &str = "--after-restart";

const TRIGGER: &str = "--trigger";
const USAGE_ERROR: u8 = 2;

/// What the user asks for. It is known before anything else is loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Run {
        /// `None` stands for the configuration of the installation.
        config: Option<PathBuf>,
        /// Whether the copy that started this one may still be running.
        after_restart: bool,
    },
    ListInputDevices {
        config: Option<PathBuf>,
    },
    /// A key of the desktop for the running copy, on Linux. Everything after `--trigger`.
    Trigger(Vec<OsString>),
    /// The help belongs on the standard output and has the exit code 0. A usage error belongs on the error output and
    /// has the exit code 2. The text ends with a line break.
    Message {
        text: String,
        exit_code: u8,
    },
}

#[derive(Parser)]
#[command(
    name = "whisper-tool",
    about = "Whisper Voice Input + Screen Capture",
    no_binary_name = true,
    infer_long_args = true,
    args_override_self = true
)]
struct Arguments {
    /// Path to configuration file [default: config.yaml of the installation]
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// List available microphone input devices and exit
    #[arg(long, visible_alias = "list-microphones")]
    list_input_devices: bool,

    /// Linux only: send a hotkey trigger to the running program over the IPC socket, then exit. ACTION is
    /// press|release|tap (default: tap). The compositor (e.g. Hyprland) binds each key to this option, see README.md
    #[arg(long, num_args = 1.., value_names = ["NAME", "ACTION"])]
    trigger: Option<Vec<OsString>>,

    #[arg(long, hide = true)]
    after_restart: bool,
}

/// `arguments` come without the name of the program.
pub fn parse(arguments: &[OsString]) -> Invocation {
    // Whatever stands around it: a key of the desktop must not end in the help or in a second copy of the program.
    if let Some(position) = arguments.iter().position(|argument| argument == TRIGGER) {
        return Invocation::Trigger(arguments[position + 1..].to_vec());
    }
    match Arguments::try_parse_from(arguments) {
        Ok(arguments) => invocation(arguments),
        Err(message) => {
            let exit_code = if message.use_stderr() { USAGE_ERROR } else { 0 };
            Invocation::Message { text: message.to_string(), exit_code }
        }
    }
}

fn invocation(arguments: Arguments) -> Invocation {
    let Arguments { config, list_input_devices, trigger, after_restart } = arguments;
    if let Some(words) = trigger {
        Invocation::Trigger(words)
    } else if list_input_devices {
        Invocation::ListInputDevices { config }
    } else {
        Invocation::Run { config, after_restart }
    }
}

/// What the program starts its own successor with, so that it reads the same configuration.
pub fn restart_arguments(config: &Path) -> [OsString; 3] {
    ["--config".into(), config.into(), AFTER_RESTART.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(words: &[&str]) -> Invocation {
        parse(&words.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn a_restarted_copy_is_told_so() {
        let run = |config: Option<&str>, after_restart| Invocation::Run {
            config: config.map(PathBuf::from),
            after_restart,
        };
        assert_eq!(parse_words(&[]), run(None, false));
        let arguments = restart_arguments(Path::new("my.yaml"));
        assert_eq!(arguments, ["--config", "my.yaml", "--after-restart"]);
        assert_eq!(parse(&arguments), run(Some("my.yaml"), true));
    }

    #[test]
    fn the_help_lists_what_the_user_can_choose() {
        let Invocation::Message { text, exit_code } = parse_words(&["--help"]) else { panic!("no help") };
        assert_eq!(exit_code, 0);
        for option in ["--config", "config.yaml", "--list-input-devices", "--list-microphones", TRIGGER] {
            assert!(text.contains(option), "{option} is missing:\n{text}");
        }
        assert!(!text.contains(AFTER_RESTART), "{text}");
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn a_usage_error_names_the_wrong_word() {
        let Invocation::Message { text, exit_code } = parse_words(&["--unknown"]) else { panic!("accepted") };
        assert_eq!(exit_code, USAGE_ERROR);
        assert!(text.contains("--unknown"), "{text}");
        assert!(text.ends_with('\n'));
    }
}
