//! Errors that nobody is waiting for.

use std::io::{self, Write};

use tool_os::error_text;

/// Writes a failure to the error output, which the program keeps in a file.
pub(crate) fn report_failure(action: &str, result: io::Result<()>) {
    write_failure(&mut io::stderr(), action, result);
}

fn write_failure(output: &mut dyn Write, action: &str, result: io::Result<()>) {
    if let Err(error) = result {
        // Without an error output there is nowhere left to complain.
        let _ = writeln!(output, "User interface: {action}: {}", error_text(&error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_failure_leaves_a_trace() {
        let mut output = Vec::new();
        write_failure(&mut output, "hide a popup", Ok(()));
        write_failure(&mut output, "show a popup", Err(io::Error::other("no screen")));
        assert_eq!(String::from_utf8(output).unwrap(), "User interface: show a popup: no screen\n");
    }
}
