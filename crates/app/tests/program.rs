//! The program itself, with calls that neither show nor record anything.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// What the socket client answers without a running program.
const NO_PROGRAM: &str = if cfg!(windows) { "only available on Linux" } else { "not found" };

struct Call {
    arguments: &'static [&'static str],
    exit_code: i32,
    /// Parts of the standard output and of the error output. An empty text stands for no output.
    output: &'static str,
    errors: &'static str,
}

const CALLS: [Call; 7] = [
    Call { arguments: &["--help"], exit_code: 0, output: "--list-input-devices", errors: "" },
    Call { arguments: &["--unknown"], exit_code: 2, output: "", errors: "--unknown" },
    Call { arguments: &["--config"], exit_code: 2, output: "", errors: "--config <PATH>" },
    Call { arguments: &["--config", ""], exit_code: 2, output: "", errors: "--config <PATH>" },
    // The settings are wrong, so that it ends before it asks the driver.
    Call { arguments: &["--list-input-devices"], exit_code: 1, output: "", errors: "beam_size" },
    Call { arguments: &["--trigger"], exit_code: 2, output: "", errors: "--trigger <name>" },
    Call { arguments: &["--trigger", "f21", "press"], exit_code: 1, output: "", errors: NO_PROGRAM },
];

/// The logs belong to the program that shows the tray icon and serves the keys.
#[test]
fn questions_are_answered_without_a_trace() {
    let installation = tempfile::tempdir().unwrap();
    let programs = installation.path().join("bin");
    let program = programs.join(format!("whisper-tool{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir(&programs).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_whisper-tool"), &program).unwrap();
    fs::write(installation.path().join("config.yaml"), "beam_size: many\n").unwrap();

    for Call { arguments, exit_code, output, errors } in CALLS {
        let answer = Command::new(&program)
            .args(arguments)
            .env("WHISPER_TOOL_SOCKET", installation.path().join("socket"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(answer.status.code(), Some(exit_code), "{arguments:?}");
        for (text, expected) in [(answer.stdout, output), (answer.stderr, errors)] {
            let text = String::from_utf8(text).unwrap();
            assert!(text.contains(expected), "{arguments:?}: {text}");
            assert_eq!(text.is_empty(), expected.is_empty(), "{arguments:?}: {text}");
        }
    }
    assert_eq!(names(installation.path()), ["bin", "config.yaml"]);
    assert_eq!(names(&programs), [program.file_name().unwrap().to_str().unwrap()]);
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}
