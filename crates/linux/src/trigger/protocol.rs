//! The language of the trigger socket: a client sends one line and gets one line back.
//!
//! ```text
//! press f21       ->  OK
//! tap ctrl+f17    ->  OK
//! tap f99         ->  ERR unknown f99
//! ```
//!
//! The replies are compared by scripts: `run.sh` takes `ERR unknown` as the sign of a living program.

use std::fmt;
use std::io::{self, Read, Write};

use thiserror::Error;
use tool_core::hotkey_event::{Edge, HotkeyEvent, Mode};
use tool_core::text;

/// What the client is told. `Display` gives the line without its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ok,
    AlreadyPressed,
    NotPressed,
    Empty,
    MissingName,
    UnknownName(String),
    WrongMode { mode: Mode, edge: Edge },
    UnknownAction(String),
}

impl fmt::Display for Reply {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => formatter.write_str("OK"),
            Self::AlreadyPressed => formatter.write_str("OK already-pressed"),
            Self::NotPressed => formatter.write_str("OK not-pressed"),
            Self::Empty => formatter.write_str("ERR empty"),
            Self::MissingName => formatter.write_str("ERR missing name"),
            Self::UnknownName(name) => write!(formatter, "ERR unknown {name}"),
            Self::WrongMode { mode, edge } => {
                let mode = match mode {
                    Mode::Hold => "hold",
                    Mode::Toggle => "toggle",
                };
                write!(formatter, "ERR mode {mode} got {}", action_word(*edge))
            }
            Self::UnknownAction(action) => write!(formatter, "ERR action {action}"),
        }
    }
}

const fn action_word(edge: Edge) -> &'static str {
    match edge {
        Edge::Press => "press",
        Edge::Release => "release",
        Edge::Tap => "tap",
    }
}

fn edge_of(action: &str) -> Option<Edge> {
    [Edge::Press, Edge::Release, Edge::Tap].into_iter().find(|edge| action_word(*edge) == action)
}

/// The form in which names are compared: lower case, without spaces at the ends and around `+`.
pub fn normalize_label(label: &str) -> String {
    let keys: Vec<_> = label.split('+').map(|key| key.trim_matches(text::is_space)).collect();
    keys.join("+").to_lowercase()
}

/// Why a name cannot be bound to an action.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum TriggerNameError {
    #[error("Hotkey trigger already bound: {}", text::quoted(.0))]
    Duplicate(String),
    /// A request is split at its spaces, so nobody could ever trigger it.
    #[error("Hotkey trigger must not contain spaces: {}", text::quoted(.0))]
    ContainsSpaces(String),
}

struct Binding {
    label: String,
    mode: Mode,
    held: bool,
}

impl Binding {
    /// Takes over the new state of the key. `Reply::Ok` means that something has happened.
    fn accept(&mut self, edge: Edge) -> Reply {
        match (self.mode, edge) {
            (Mode::Hold, Edge::Press) if self.held => Reply::AlreadyPressed,
            (Mode::Hold, Edge::Release) if !self.held => Reply::NotPressed,
            (Mode::Hold, Edge::Press | Edge::Release) => {
                self.held = edge == Edge::Press;
                Reply::Ok
            }
            (Mode::Toggle, Edge::Tap) => Reply::Ok,
            (mode, edge) => Reply::WrongMode { mode, edge },
        }
    }
}

/// Knows the names and which of them are held down at the moment.
///
/// The compositor decides which key stands behind a name. It can send a press twice or lose a release,
/// so every request is checked against the state.
#[derive(Default)]
pub struct TriggerDispatcher {
    bindings: Vec<Binding>,
}

impl TriggerDispatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number that the events of this name will carry.
    pub fn bind(&mut self, label: &str, mode: Mode) -> Result<usize, TriggerNameError> {
        let label = normalize_label(label);
        if label.contains(text::is_space) {
            return Err(TriggerNameError::ContainsSpaces(label));
        }
        if self.position(&label).is_some() {
            return Err(TriggerNameError::Duplicate(label));
        }
        self.bindings.push(Binding { label, mode, held: false });
        Ok(self.bindings.len() - 1)
    }

    /// Understands one request. Words after the second one are ignored.
    pub fn dispatch(&mut self, request: &str) -> (Reply, Option<HotkeyEvent>) {
        let mut words = text::words(request);
        let Some(action) = words.next().map(str::to_lowercase) else { return (Reply::Empty, None) };
        let Some(label) = words.next().map(normalize_label) else { return (Reply::MissingName, None) };
        let Some(binding) = self.position(&label) else { return (Reply::UnknownName(label), None) };
        let Some(edge) = edge_of(&action) else { return (Reply::UnknownAction(action), None) };
        let reply = self.bindings[binding].accept(edge);
        let event = (reply == Reply::Ok).then_some(HotkeyEvent { binding, edge });
        (reply, event)
    }

    /// Serves one client: reads its request, reports the event, sends the reply.
    ///
    /// An error means that no request has arrived.
    pub fn serve(
        &mut self,
        client: &mut (impl Read + Write),
        on_event: &mut impl FnMut(HotkeyEvent),
    ) -> io::Result<()> {
        let request = read_line(client)?;
        let (reply, event) = self.dispatch(&request);
        if let Some(event) = event {
            on_event(event);
        }
        // The key counts even if the client does not wait for the reply.
        let _ = client.write_all(format!("{reply}\n").as_bytes());
        Ok(())
    }

    fn position(&self, label: &str) -> Option<usize> {
        self.bindings.iter().position(|binding| binding.label == label)
    }
}

/// Sends a request and returns the reply without its end.
pub fn exchange(daemon: &mut (impl Read + Write), request: &str) -> io::Result<String> {
    daemon.write_all(format!("{request}\n").as_bytes()).map_err(name_timeout)?;
    Ok(read_line(daemon)?.trim_matches(text::is_space).to_owned())
}

/// Reads up to the end of the first line. A connection that was closed before it ends the line too.
pub fn read_line(stream: &mut impl Read) -> io::Result<String> {
    /// A client that never ends its line must not fill the memory.
    const LONGEST: usize = 4096;
    let mut bytes = Vec::new();
    let mut piece = [0; 1024];
    while !bytes.contains(&b'\n') && bytes.len() < LONGEST {
        match stream.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => bytes.extend_from_slice(&piece[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(name_timeout(error)),
        }
    }
    let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or_default();
    Ok(String::from_utf8_lossy(line).into_owned())
}

/// The system reports the end of a time limit as "resource temporarily unavailable".
pub(super) fn name_timeout(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            io::Error::new(io::ErrorKind::TimedOut, "timed out")
        }
        _ => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_carry_the_number_of_their_binding() {
        let mut dispatcher = TriggerDispatcher::new();
        let voice = dispatcher.bind("F21", Mode::Hold).unwrap();
        let focus = dispatcher.bind("ctrl+f17", Mode::Toggle).unwrap();
        assert_ne!(voice, focus);
        let pressed = Some(HotkeyEvent { binding: voice, edge: Edge::Press });
        assert_eq!(dispatcher.dispatch("press f21"), (Reply::Ok, pressed));
        let tapped = Some(HotkeyEvent { binding: focus, edge: Edge::Tap });
        assert_eq!(dispatcher.dispatch("tap ctrl+f17"), (Reply::Ok, tapped));
    }

    #[test]
    fn spaces_around_the_plus_sign_do_not_matter() {
        assert_eq!(normalize_label(" Ctrl  +\tF17 "), "ctrl+f17");
        let mut dispatcher = TriggerDispatcher::new();
        dispatcher.bind("ctrl + f17", Mode::Toggle).unwrap();
        assert_eq!(dispatcher.dispatch("tap ctrl+f17").0, Reply::Ok);
    }

    #[test]
    fn names_that_nobody_can_send_are_refused() {
        let error = TriggerDispatcher::new().bind("Scroll Lock", Mode::Toggle).unwrap_err();
        assert_eq!(error.to_string(), "Hotkey trigger must not contain spaces: 'scroll lock'");
    }

    /// The compositor can lose a release. The next press is then only confirmed, and the release after
    /// it ends the recording.
    #[test]
    fn a_lost_release_is_made_up_by_the_next_one() {
        let mut dispatcher = TriggerDispatcher::new();
        let binding = dispatcher.bind("f21", Mode::Hold).unwrap();
        dispatcher.dispatch("press f21");
        assert_eq!(dispatcher.dispatch("press f21"), (Reply::AlreadyPressed, None));
        let released = Some(HotkeyEvent { binding, edge: Edge::Release });
        assert_eq!(dispatcher.dispatch("release f21"), (Reply::Ok, released));
        assert_eq!(dispatcher.dispatch("release f21"), (Reply::NotPressed, None));
    }

    #[test]
    fn a_reached_time_limit_has_a_readable_name() {
        let error = name_timeout(io::ErrorKind::WouldBlock.into());
        assert_eq!((error.kind(), error.to_string().as_str()), (io::ErrorKind::TimedOut, "timed out"));
        let error = name_timeout(io::ErrorKind::ConnectionReset.into());
        assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
    }
}
