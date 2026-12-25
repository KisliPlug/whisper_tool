//! What the tests of the other crates share: recorded behaviour of the original program, and some material.
//!
//! Every file with recorded behaviour has the shape `{"cases": [{"input": ..., "output": ...}]}`. Other keys
//! explain how the cases were recorded.

pub mod harness;

use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::{fs, iter};

use serde_json::Value;

/// A program that waits for a minute, and its arguments.
pub const SLEEPER: (&str, &[&str]) =
    if cfg!(windows) { ("ping", &["-n", "60", "127.0.0.1"]) } else { ("sleep", &["60"]) };

pub struct Case {
    /// Position in the file, for messages of failed assertions.
    pub index: usize,
    pub input: Value,
    pub output: Value,
}

/// Reads `tests/fixtures/<name>.json` of a crate.
///
/// `crate_folder` is `env!("CARGO_MANIFEST_DIR")` of the caller.
///
/// # Panics
///
/// When the file is missing or has another shape: a test without its cases must not pass.
pub fn load(crate_folder: &str, name: &str) -> Vec<Case> {
    let cases = document(crate_folder, name)["cases"].take();
    let Value::Array(cases) = cases else { panic!("{name}: `cases` is not a list") };
    assert!(!cases.is_empty(), "{name}: no cases");
    let case = |(index, mut case): (usize, Value)| {
        assert!(case.get("input").is_some() && case.get("output").is_some(), "{name}: case {index}");
        Case { index, input: case["input"].take(), output: case["output"].take() }
    };
    cases.into_iter().enumerate().map(case).collect()
}

/// Gives every case of a file to `check`, which panics when something is not as it was recorded.
///
/// The cases in `changed` are different on purpose. Each one has a reason, and it really has to be different.
///
/// # Panics
///
/// When a case is not as it should be.
pub fn replay(crate_folder: &str, name: &str, changed: &[(usize, &str)], mut check: impl FnMut(Case)) {
    let cases = load(crate_folder, name);
    for (index, reason) in changed {
        assert!(*index < cases.len(), "{name}: there is no case {index}, but: {reason}");
    }
    for case in cases {
        let index = case.index;
        let Some((_, reason)) = changed.iter().find(|(changed, _)| *changed == index) else {
            check(case);
            continue;
        };
        let result = panic::catch_unwind(AssertUnwindSafe(|| check(case)));
        assert!(result.is_err(), "{name}: case {index} is as it was recorded, but: {reason}");
    }
}

/// Reads a whole file, for tables that are not lists of cases.
///
/// # Panics
///
/// When the file is missing or is not JSON.
pub fn document(crate_folder: &str, name: &str) -> Value {
    let path = Path::new(crate_folder).join("tests/fixtures").join(format!("{name}.json"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Starts [`SLEEPER`].
///
/// # Panics
///
/// When the system does not have it.
pub fn sleeper() -> Child {
    let (program, arguments) = SLEEPER;
    let mut command = Command::new(program);
    command.args(arguments).stdout(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command.spawn().unwrap_or_else(|error| panic!("{program}: {error}"))
}

/// Bytes that cannot be compressed, others for each seed.
pub fn noise(seed: u32, length: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9) | 1;
    let next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 24) as u8
    };
    iter::repeat_with(next).take(length).collect()
}
