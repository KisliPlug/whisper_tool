//! What reaches the error output while it is silenced.
#![cfg(unix)]

use std::env;
use std::io::{self, Write};
use std::process::Command;

use tool_os::error_output;

#[test]
fn only_messages_of_libraries_are_hidden() {
    let mut program = Command::new(env::current_exe().unwrap());
    let output = program.args(["--exact", "writer", "--ignored"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "program\nits process\nlibrary afterwards\n");
}

/// Has a process of its own, because the silence is one for the whole process.
#[test]
#[ignore = "is started by the other test"]
fn writer() {
    error_output::silence(|| {
        io::stderr().write_all(b"library\n").unwrap();
        error_output::write_line("program");
        let mut process = Command::new("sh");
        process.args(["-c", "echo its process >&2"]).stderr(error_output::inherit());
        assert!(process.status().unwrap().success());
    });
    io::stderr().write_all(b"library afterwards\n").unwrap();
}
