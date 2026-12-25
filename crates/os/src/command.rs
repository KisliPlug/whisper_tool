//! Runs external programs and waits for their end.

use std::ffi::OsStr;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use tool_core::stop_switch::StopSwitch;
use wait_timeout::ChildExt;

/// How often a running program is checked for a stop.
const STOP_INTERVAL: Duration = Duration::from_millis(50);

/// How long the output of a program may stay open after its end. A process that it has left in the background can
/// do that.
const OUTPUT_LIMIT: Duration = Duration::from_secs(1);

/// Runs programs and waits for them. Tests replace it by recorded answers.
pub trait CommandRunner: Send + Sync {
    /// Whether the program is installed, that is, found through `PATH`.
    fn is_available(&self, program: &str) -> bool;

    fn run(&self, command: &CommandSpec<'_>) -> Result<CommandOutput, CommandError>;

    /// Like `run`, for a program that waits for the user. The switch ends it early; then the output has
    /// no exit code. Without an implementation of its own this is `run`, for answers that come at once.
    fn run_until_stopped(
        &self,
        command: &CommandSpec<'_>,
        _stop: &StopSwitch,
    ) -> Result<CommandOutput, CommandError> {
        self.run(command)
    }
}

pub struct CommandSpec<'a> {
    pub program: &'a str,
    pub arguments: &'a [&'a OsStr],
    /// `None` leaves the program without input.
    pub stdin: Option<&'a [u8]>,
    pub output: OutputMode,
    /// The program is ended when it takes longer.
    pub timeout: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputMode {
    /// For programs that leave a process in the background, such as `wl-copy`: waiting for the end of
    /// their output would mean waiting for that process.
    Discard,
    Capture,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandOutput {
    /// `None` when a signal or the stop switch ended the program.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl CommandOutput {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug)]
pub enum CommandError {
    NotFound,
    TimedOut,
    Io(io::Error),
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("the program is not installed"),
            Self::TimedOut => formatter.write_str("the program did not finish in time"),
            Self::Io(error) => formatter.write_str(&crate::error_text(error)),
        }
    }
}

impl std::error::Error for CommandError {}

/// Starts real programs.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemCommands;

impl CommandRunner for SystemCommands {
    fn is_available(&self, program: &str) -> bool {
        find_program(program).is_some()
    }

    fn run(&self, command: &CommandSpec<'_>) -> Result<CommandOutput, CommandError> {
        self.run_until_stopped(command, &StopSwitch::new())
    }

    fn run_until_stopped(
        &self,
        command: &CommandSpec<'_>,
        stop: &StopSwitch,
    ) -> Result<CommandOutput, CommandError> {
        execute(command, stop, OUTPUT_LIMIT)
    }
}

/// The file that `PATH` gives for a program name.
pub fn find_program(program: &str) -> Option<PathBuf> {
    which::which(Path::new(program)).ok()
}

/// `output_limit` is for each of the two outputs, from the end of the program on.
fn execute(
    command: &CommandSpec<'_>,
    stop: &StopSwitch,
    output_limit: Duration,
) -> Result<CommandOutput, CommandError> {
    let mut child = start(command)?;
    // Each pipe has its own thread, so that a full one cannot stop the program. Nobody waits for the threads:
    // they end with the last process that has the other end of the pipe.
    if let Some((mut pipe, bytes)) = child.stdin.take().zip(command.stdin.map(<[u8]>::to_vec)) {
        thread::spawn(move || {
            // A program that ends without reading its input tells the result by its exit code.
            let _ = pipe.write_all(&bytes);
        });
    }
    let (stdout, stderr) = (read(child.stdout.take()), read(child.stderr.take()));
    let code = wait(&mut child, command.timeout, stop)?;
    let (stdout, stderr) = (collect(&stdout, output_limit), collect(&stderr, output_limit));
    Ok(CommandOutput { code, stdout, stderr })
}

fn start(command: &CommandSpec<'_>) -> Result<Child, CommandError> {
    let output = || match command.output {
        OutputMode::Discard => Stdio::null(),
        OutputMode::Capture => Stdio::piped(),
    };
    let mut process = Command::new(command.program);
    process
        .args(command.arguments)
        .stdin(if command.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(output())
        .stderr(output());
    detach_from_terminal(&mut process);
    process.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => CommandError::NotFound,
        _ => CommandError::Io(error),
    })
}

/// Ctrl+C in the terminal ends this program, not the one it has started.
///
/// [`SystemCommands`] does it by itself. Call it before the start of a program that runs in the background.
#[cfg(unix)]
pub fn detach_from_terminal(process: &mut Command) {
    use std::os::unix::process::CommandExt;
    process.process_group(0);
}

/// Without this a console window would flash up.
///
/// [`SystemCommands`] does it by itself. Call it before the start of a program that runs in the background.
#[cfg(windows)]
pub fn detach_from_terminal(process: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    process.creation_flags(CREATE_NO_WINDOW);
}

fn wait(child: &mut Child, timeout: Duration, stop: &StopSwitch) -> Result<Option<i32>, CommandError> {
    let started = Instant::now();
    let ended_early = loop {
        let left = timeout.saturating_sub(started.elapsed());
        match child.wait_timeout(left.min(STOP_INTERVAL)) {
            Ok(Some(status)) => return Ok(status.code()),
            Ok(None) if stop.is_stopped() => break Ok(None),
            Ok(None) if left.is_zero() => break Err(CommandError::TimedOut),
            Ok(None) => {}
            Err(error) => break Err(CommandError::Io(error)),
        }
    };
    // It may have ended by itself in the meantime. The call below collects it in both cases.
    let _ = end(child);
    child.wait().map_err(CommandError::Io)?;
    ended_early
}

/// Ends the program with everything that it has started: it can be a script around the real program.
#[cfg(unix)]
fn end(child: &mut Child) -> io::Result<()> {
    use rustix::process::{Pid, Signal, kill_process_group};
    // The group exists since the start and has the number of the program.
    Ok(kill_process_group(Pid::from_child(child), Signal::KILL)?)
}

#[cfg(windows)]
fn end(child: &mut Child) -> io::Result<()> {
    child.kill()
}

/// Reads until the end of the output. The pieces arrive one after another.
fn read(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (sender, pieces) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(count @ 1..) if sender.send(buffer[..count].to_vec()).is_ok() => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    // What arrived before an error is still worth showing.
                    _ => return,
                }
            }
        });
    }
    pieces
}

/// Call it when the program has ended.
fn collect(pieces: &Receiver<Vec<u8>>, limit: Duration) -> Vec<u8> {
    let end = Instant::now() + limit;
    let mut bytes = Vec::new();
    while let Ok(piece) = pieces.recv_timeout(end.saturating_duration_since(Instant::now())) {
        bytes.extend(piece);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use tool_fixtures::SLEEPER;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(60);

    /// For the program, and then for the rest of its output.
    #[derive(Clone, Copy)]
    struct Limits {
        program: Duration,
        output: Duration,
    }

    /// Enough even on a busy computer.
    const PATIENT: Limits = Limits { program: PATIENCE, output: PATIENCE };
    const HASTY: Limits = Limits { program: Duration::from_millis(200), output: PATIENCE };

    #[cfg(windows)]
    fn run_script(script: &str, stdin: Option<&[u8]>, limits: Limits) -> Result<CommandOutput, CommandError> {
        run("cmd", &["/d", "/c", script], stdin, limits)
    }

    #[cfg(unix)]
    fn run_script(script: &str, stdin: Option<&[u8]>, limits: Limits) -> Result<CommandOutput, CommandError> {
        run("sh", &["-c", script], stdin, limits)
    }

    fn run(
        program: &str,
        arguments: &[&str],
        stdin: Option<&[u8]>,
        limits: Limits,
    ) -> Result<CommandOutput, CommandError> {
        let arguments: Vec<_> = arguments.iter().map(OsStr::new).collect();
        let (output, timeout) = (OutputMode::Capture, limits.program);
        let command = CommandSpec { program, arguments: &arguments, stdin, output, timeout };
        execute(&command, &StopSwitch::new(), limits.output)
    }

    #[test]
    fn returns_output_and_exit_code() {
        let output = run_script("echo out& echo err 1>&2& exit 3", None, PATIENT).unwrap();
        assert_eq!(output.code, Some(3));
        assert!(!output.succeeded());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "out");
        assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "err");
    }

    #[test]
    fn large_input_and_output_do_not_block_each_other() {
        let input = "0123456789\n".repeat(50_000);
        let script = if cfg!(windows) { "findstr 0" } else { "cat" };
        let output = run_script(script, Some(input.as_bytes()), PATIENT).unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).lines().count(), 50_000);
    }

    #[test]
    fn missing_programs_are_told_apart() {
        const NAME: &str = "whisper-no-such-program";
        assert!(!SystemCommands.is_available(NAME));
        assert!(matches!(run(NAME, &[], None, PATIENT), Err(CommandError::NotFound)));
    }

    #[test]
    fn slow_programs_are_ended() {
        let started = Instant::now();
        let result = run(SLEEPER.0, SLEEPER.1, None, HASTY);
        assert!(matches!(result, Err(CommandError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(40));
    }

    /// Goes on for 20 seconds after the end of the script, and keeps its output open.
    const LEFT_BEHIND: &str = if cfg!(windows) { "start /b ping -n 20 127.0.0.1" } else { "sleep 20" };

    #[test]
    fn nobody_waits_for_a_process_that_was_left_behind() {
        let started = Instant::now();
        let limits = Limits { output: Duration::from_secs(2), ..PATIENT };
        let output = run_script(&format!("{LEFT_BEHIND} & echo out"), None, limits).unwrap();
        assert_eq!(output.code, Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).contains("out"), "{output:?}");
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn the_limit_does_not_depend_on_a_process_that_was_left_behind() {
        let foreground = if cfg!(windows) { "ping -n 20 127.0.0.1" } else { "sleep 20" };
        let started = Instant::now();
        let result = run_script(&format!("{LEFT_BEHIND} & {foreground}"), None, HASTY);
        assert!(matches!(result, Err(CommandError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    #[cfg(unix)]
    #[test]
    fn what_a_slow_program_has_started_ends_with_it() {
        let command = CommandSpec {
            program: "sh",
            arguments: &["-c", "sleep 300 & echo started; sleep 300"].map(OsStr::new),
            stdin: None,
            output: OutputMode::Capture,
            timeout: Duration::ZERO,
        };
        let mut child = start(&command).unwrap();
        let output = read(child.stdout.take());
        assert_eq!(output.recv_timeout(PATIENCE).unwrap(), b"started\n");
        let result = wait(&mut child, command.timeout, &StopSwitch::new());
        assert!(matches!(result, Err(CommandError::TimedOut)));
        // The output ends when nobody can write to it any more.
        assert_eq!(output.recv_timeout(PATIENCE), Err(mpsc::RecvTimeoutError::Disconnected));
    }

    #[test]
    fn the_switch_ends_a_program_early() {
        let started = Instant::now();
        let stop = StopSwitch::new();
        let arguments: Vec<_> = SLEEPER.1.iter().map(OsStr::new).collect();
        let command = CommandSpec {
            program: SLEEPER.0,
            arguments: &arguments,
            stdin: None,
            output: OutputMode::Capture,
            timeout: Duration::from_secs(120),
        };
        let output = thread::scope(|scope| {
            let waiting = scope.spawn(|| SystemCommands.run_until_stopped(&command, &stop));
            stop.stop();
            waiting.join().unwrap().unwrap()
        });
        assert_eq!(output.code, None);
        assert!(started.elapsed() < Duration::from_secs(40));
    }
}
