//! The language of the trigger socket, spoken by both sides.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Component, Path};

use serde_json::{Value, json};
use tool_core::hotkey_event::{Edge, HotkeyEvent, Mode};
use tool_fixtures::Case;
use tool_linux::trigger::{
    Reply, SocketEnvironment, TriggerDispatcher, TriggerError, exchange, normalize_label, run_client_with,
    socket_path,
};

use crate::replay::support::{from_hex, list, load, replay, text, texts};

/// The other side of a connection.
struct Peer {
    /// What it sends, one piece per read. Then it closes the connection.
    pieces: VecDeque<io::Result<Vec<u8>>>,
    listens: bool,
    received: Vec<u8>,
    /// How often somebody has read from the connection.
    reads: usize,
}

impl Peer {
    fn sending(pieces: impl IntoIterator<Item = io::Result<Vec<u8>>>) -> Self {
        Self { pieces: pieces.into_iter().collect(), listens: true, received: Vec::new(), reads: 0 }
    }

    /// `None` when nothing has arrived.
    fn received(&self) -> Option<String> {
        (!self.received.is_empty()).then(|| String::from_utf8_lossy(&self.received).into_owned())
    }
}

impl Read for Peer {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        let Some(piece) = self.pieces.pop_front() else { return Ok(0) };
        let mut piece = piece?;
        let rest = piece.split_off(piece.len().min(buffer.len()));
        if !rest.is_empty() {
            self.pieces.push_front(Ok(rest));
        }
        buffer[..piece.len()].copy_from_slice(&piece);
        Ok(piece.len())
    }
}

impl Write for Peer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.listens {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.received.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `None` when nothing went wrong.
fn failure(recorded: &Value) -> Option<io::Error> {
    let kind = match recorded["type"].as_str()? {
        "TimeoutError" => io::ErrorKind::TimedOut,
        "ConnectionRefusedError" => io::ErrorKind::ConnectionRefused,
        "ConnectionResetError" => io::ErrorKind::ConnectionReset,
        "PermissionError" => io::ErrorKind::PermissionDenied,
        other => panic!("unknown failure {other}"),
    };
    Some(io::Error::new(kind, text(&recorded["message"])))
}

fn mode(recorded: &Value) -> Mode {
    match text(recorded) {
        "hold" => Mode::Hold,
        "toggle" => Mode::Toggle,
        other => panic!("unknown mode {other}"),
    }
}

/// The program that the clients talk to.
struct Daemon {
    dispatcher: TriggerDispatcher,
    labels: Vec<String>,
}

impl Daemon {
    /// The bindings are recorded as `["hold", "f21"]`.
    fn new(bindings: &Value) -> Self {
        let mut dispatcher = TriggerDispatcher::new();
        let bind = |binding: &Value| {
            let label = text(&binding[1]);
            dispatcher.bind(label, mode(&binding[0])).expect("a new name");
            label.to_owned()
        };
        let labels = list(bindings).iter().map(bind).collect();
        Self { dispatcher, labels }
    }

    fn with_usual_names() -> Self {
        Self::new(&json!([
            ["hold", "f21"],
            ["hold", "f19"],
            ["toggle", "ctrl+f17"],
            ["toggle", "f20"],
            ["toggle", "f17"],
            ["toggle", "f18"]
        ]))
    }

    /// Returns what has happened in the recorded form.
    fn serve(&mut self, client: &mut Peer) -> io::Result<Vec<Value>> {
        let mut events = Vec::new();
        self.dispatcher.serve(client, &mut |event| events.push(event))?;
        Ok(events.into_iter().map(|event| self.recorded_form(event)).collect())
    }

    /// `["f21", "press"]`
    fn recorded_form(&self, event: HotkeyEvent) -> Value {
        let action = match event.edge {
            Edge::Press => "press",
            Edge::Release => "release",
            Edge::Tap => "tap",
        };
        json!([self.labels[event.binding], action])
    }
}

#[test]
fn names_have_one_form() {
    const CHANGED: &[(usize, &str)] = &[
        (0, "a name is always a text"),
        (9, "spaces around `+` are dropped, because they would split the request"),
    ];
    replay("ipc_normalize", CHANGED, |Case { index, input, output }| {
        assert_eq!(normalize_label(text(&input)), text(&output), "case {index}");
    });
}

#[test]
fn a_name_is_bound_only_once() {
    const CHANGED: &[(usize, &str)] = &[(8, "spaces around `+` are dropped")];
    replay("ipc_bindings", CHANGED, |Case { index, input, output }| {
        let mut dispatcher = TriggerDispatcher::new();
        let error = list(&input)
            .iter()
            .find_map(|binding| dispatcher.bind(text(&binding[1]), mode(&binding[0])).err())
            .map(|error| error.to_string());
        assert_eq!(error.as_deref(), output["error"]["message"].as_str(), "case {index}");
        let registered = output["registered"].as_object().unwrap();
        // Nobody can send an empty name.
        for (label, first_mode) in registered.iter().filter(|(label, _)| !label.is_empty()) {
            let action = if first_mode == "hold" { "press" } else { "tap" };
            assert_eq!(dispatcher.dispatch(&format!("{action} {label}")).0, Reply::Ok, "case {index}");
        }
    });
}

#[test]
fn requests_get_the_recorded_replies() {
    for Case { index, input, output } in load("ipc_dispatch") {
        let mut daemon = Daemon::new(&input["bindings"]);
        for (request, expected) in texts(&input["lines"]).into_iter().zip(list(&output)) {
            let (reply, event) = daemon.dispatcher.dispatch(request);
            assert_eq!(reply.to_string(), text(&expected["reply"]), "case {index}: {request}");
            let fired: Vec<_> = event.into_iter().map(|event| daemon.recorded_form(event)).collect();
            assert_eq!(Value::from(fired), expected["fired"], "case {index}: {request}");
        }
    }
}

#[test]
fn a_request_may_arrive_in_pieces() {
    let piece = |recorded: &Value| match failure(&recorded["error"]) {
        Some(error) => Err(error),
        None => Ok(from_hex(&recorded["hex"])),
    };
    for Case { index, input, output } in load("ipc_serve_framing") {
        let mut daemon = Daemon::with_usual_names();
        let (mut fired, mut failures) = (Vec::new(), 0);
        for (connection, expected) in list(&input["connections"]).iter().zip(list(&output["clients"])) {
            let mut client = Peer::sending(list(connection).iter().map(piece));
            client.listens = input["send_fails"] == false;
            match daemon.serve(&mut client) {
                Ok(events) => fired.extend(events),
                Err(_) => failures += 1,
            }
            assert_eq!(client.received().as_deref(), expected["reply"].as_str(), "case {index}");
            assert_eq!(client.reads, expected["recv_calls"], "case {index}");
        }
        assert_eq!(Value::from(fired), output["fired"], "case {index}");
        assert_eq!(failures, list(&output["log"]).len(), "case {index}");
    }
}

/// Sends a recorded request to a peer with the recorded reply. Returns this reply and the bytes sent.
fn ask(input: &Value) -> (io::Result<String>, Option<String>) {
    let pieces = list(&input["reply_chunks_hex"]).iter().map(|piece| Ok(from_hex(piece)));
    let mut daemon = Peer::sending(pieces.chain(failure(&input["failures"]["recv"]).map(Err)));
    let request = format!("{} {}", text(&input["action"]), text(&input["name"]));
    let reply = exchange(&mut daemon, &request);
    (reply, daemon.received())
}

#[test]
fn the_client_reads_the_recorded_replies() {
    const CHANGED: &[(usize, &str)] = &[
        (4, "the first line is the whole reply"),
        (10, "without a connection nothing is sent; the command lines below have the same case"),
        (11, "the same"),
        (12, "the same"),
    ];
    replay("ipc_send_trigger", CHANGED, |Case { index, input, output }| {
        let (reply, sent) = ask(&input);
        assert_eq!(sent.as_deref(), output["client"]["sent"].as_str(), "case {index}");
        let error = reply.as_ref().err().map(ToString::to_string);
        assert_eq!(error.as_deref(), output["error"]["message"].as_str(), "case {index}");
        assert_eq!(reply.ok().as_deref(), output["returned"].as_str(), "case {index}");
    });
}

#[test]
fn a_reply_ends_with_its_first_line() {
    let (reply, _) = ask(&json!({"action": "tap", "name": "f17", "reply_chunks_hex": ["4f4b0a6d6f72650a"]}));
    assert_eq!(reply.unwrap(), "OK");
}

/// The way from the client of a recorded case to the program.
struct Route<'a> {
    input: &'a Value,
    sent: Option<String>,
    fired: Vec<Value>,
}

impl Route<'_> {
    fn send(&mut self, request: &str) -> Result<String, TriggerError> {
        if self.input["socket_exists"] == false {
            return Err(TriggerError::NotRunning("/run/user/1000/whisper-tool.1000.sock".into()));
        }
        let failures = &self.input["failures"];
        if let Some(error) = failure(&failures["connect"]) {
            return Err(error.into());
        }
        let mut daemon = Peer::sending(failure(&failures["recv"]).map(Err));
        if self.input["server_replies"] == true {
            let mut client = Peer::sending([Ok(format!("{request}\n").into_bytes())]);
            self.fired = Daemon::with_usual_names().serve(&mut client)?;
            daemon.pieces.push_back(Ok(client.received));
        }
        let reply = exchange(&mut daemon, request);
        self.sent = daemon.received();
        Ok(reply?)
    }
}

/// The program has another name, which is part of these messages.
const RENAMED: &[(usize, &str)] = &[
    (0, "usage: whisper-tool --trigger <name> [press|release|tap]\n"),
    (
        30,
        "trigger error: Trigger socket /run/user/1000/whisper-tool.1000.sock not found \
         — is `whisper-tool` running?\n",
    ),
];

#[test]
fn the_command_line_of_the_client_works_as_recorded() {
    for Case { index, input, output } in load("trigger_cli") {
        let arguments: Vec<_> = texts(&input["argv"]).into_iter().map(OsString::from).collect();
        let mut route = Route { input: &input, sent: None, fired: Vec::new() };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_client_with(&arguments, &mut out, &mut err, |request| route.send(request));
        assert_eq!(code, output["exit_code"], "case {index}");
        assert_eq!(String::from_utf8(out).unwrap(), output["stdout"], "case {index}");
        let renamed = RENAMED.iter().find(|(renamed, _)| *renamed == index);
        let message = renamed.map_or_else(|| text(&output["stderr"]), |(_, message)| *message);
        assert_eq!(String::from_utf8(err).unwrap(), message, "case {index}");
        assert_eq!(route.sent.as_deref(), output["sent"].as_str(), "case {index}");
        assert_eq!(Value::from(route.fired), output["fired"], "case {index}");
    }
}

#[test]
fn the_socket_is_at_the_recorded_place() {
    // A dot for the current folder may be left out.
    let parts = |path: &Path| -> Vec<OsString> {
        let parts = path.components().filter(|part| *part != Component::CurDir);
        parts.map(|part| part.as_os_str().to_owned()).collect()
    };
    for Case { index, input, output } in load("socket_path") {
        let variable = |name: &str| input["env"][name].as_str().map(OsString::from);
        let environment = SocketEnvironment {
            override_path: variable("WHISPER_TOOL_SOCKET"),
            runtime_dir: variable("XDG_RUNTIME_DIR"),
            uid: input["uid"].as_u64().unwrap() as u32,
        };
        let path = socket_path(&environment);
        assert_eq!(parts(&path), parts(Path::new(text(&output))), "case {index}");
    }
}
