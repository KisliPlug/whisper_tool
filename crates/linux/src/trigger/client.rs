//! `whisper-tool --trigger <name> [press|release|tap]`, which the compositor starts for every key event.
//!
//! It has to be quick: a release that comes while the client of the press is still starting can get lost.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use thiserror::Error;
use tool_os::error_text;

const USAGE: &str = "usage: whisper-tool --trigger <name> [press|release|tap]";

/// Why a request got no reply.
#[derive(Debug, Error)]
pub enum TriggerError {
    #[error("Trigger socket {0} not found — is `whisper-tool` running?")]
    NotRunning(PathBuf),
    #[error("{}", error_text(.0))]
    Failed(#[from] io::Error),
    #[error("only available on Linux")]
    Unsupported,
}

/// Runs the client with the arguments that follow `--trigger` and returns the exit code: 0 when the
/// program has accepted the event, 1 when it has not, 2 when the name is missing.
pub fn run_client(arguments: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    run_client_with(arguments, out, err, send)
}

/// Like [`run_client`], with a function of the caller that sends the request and returns the reply.
pub fn run_client_with(
    arguments: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
    send: impl FnOnce(&str) -> Result<String, TriggerError>,
) -> u8 {
    let Some(request) = request(arguments) else {
        print(err, USAGE);
        return 2;
    };
    match send(&request) {
        Ok(reply) => {
            print(out, &reply);
            u8::from(!reply.starts_with("OK"))
        }
        Err(error) => {
            print(err, &format!("trigger error: {error}"));
            1
        }
    }
}

/// The name comes first on the command line and second in the request.
fn request(arguments: &[OsString]) -> Option<String> {
    let name = arguments.first()?.to_string_lossy();
    let action = arguments.get(1).map_or("tap".to_owned(), |action| action.to_string_lossy().to_lowercase());
    Some(format!("{action} {name}"))
}

fn print(stream: &mut dyn Write, line: &str) {
    // The compositor starts the client without a terminal. The exit code tells the result as well.
    let _ = writeln!(stream, "{line}");
}

#[cfg(unix)]
fn send(request: &str) -> Result<String, TriggerError> {
    use super::socket_path::{SocketEnvironment, socket_path};

    let path = socket_path(&SocketEnvironment::current());
    if !path.exists() {
        return Err(TriggerError::NotRunning(path));
    }
    let mut daemon = super::connection::connect(&path)?;
    Ok(super::protocol::exchange(&mut daemon, request)?)
}

#[cfg(not(unix))]
fn send(_request: &str) -> Result<String, TriggerError> {
    Err(TriggerError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(arguments: &[&str]) -> (u8, String, String) {
        let arguments: Vec<_> = arguments.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_client(&arguments, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    #[test]
    fn a_missing_name_is_explained() {
        assert_eq!(run(&[]), (2, String::new(), format!("{USAGE}\n")));
    }

    #[cfg(windows)]
    #[test]
    fn other_systems_say_that_there_is_no_socket() {
        let expected = "trigger error: only available on Linux\n".to_owned();
        assert_eq!(run(&["f21", "press"]), (1, String::new(), expected));
    }

    #[test]
    fn a_closed_output_does_not_change_the_result() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let send = |_: &str| Ok("OK".to_owned());
        assert_eq!(run_client_with(&["f17".into()], &mut Closed, &mut Closed, send), 0);
    }
}
