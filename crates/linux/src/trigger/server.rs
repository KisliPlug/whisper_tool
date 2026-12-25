//! The socket through which the compositor reports key events.

use std::fs::{self, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::net::sockopt::{Timeout, set_socket_timeout};
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, bind, listen, socket_with};
use tool_core::activity_log::ActivityLog;
use tool_core::hotkey_event::HotkeyEvent;
use tool_os::error_text;

use super::instance::{InstanceLock, ServerError, SocketFile, make_room};
use super::protocol::TriggerDispatcher;

/// Clients that may wait while another one is being served.
const QUEUE: i32 = 8;
/// Nobody needs longer for a request, and the others wait for it.
const REQUEST_LIMIT: Duration = Duration::from_secs(1);
/// How often the thread looks whether it has to stop.
const STOP_INTERVAL: Duration = Duration::from_millis(100);
/// Rest after an error that may stay for a while, such as too many open files. It keeps the log short.
const ERROR_PAUSE: Duration = Duration::from_secs(1);

/// Serves the clients one after another until it is stopped or dropped.
pub struct TriggerServer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Removes the file of the socket after the thread has ended.
    _file: SocketFile,
}

impl TriggerServer {
    /// Opens the socket. Call it when the program can handle events: the file says that it is ready.
    ///
    /// `on_event` gets the events in the order of the requests. The client waits for it, so it must
    /// return quickly.
    pub fn start(
        lock: &InstanceLock,
        dispatcher: TriggerDispatcher,
        on_event: impl FnMut(HotkeyEvent) + Send + 'static,
        log: Arc<dyn ActivityLog>,
    ) -> Result<Self, ServerError> {
        Self::start_service(lock, Service { dispatcher, on_event, log, request_limit: REQUEST_LIMIT })
    }

    fn start_service(
        lock: &InstanceLock,
        service: Service<impl FnMut(HotkeyEvent) + Send + 'static>,
    ) -> Result<Self, ServerError> {
        let path = lock.socket_path();
        let failed = |error| ServerError::Failed { path: path.to_owned(), error };
        // The first version of the program ignores the lock and may have been started in the meantime.
        make_room(path)?;
        let (listener, file) = open(path).map_err(failed)?;
        service.log.info(&format!("IPC_LISTEN   | socket={}", path.display()));
        let stop = Arc::new(AtomicBool::new(false));
        let is_stopped = Arc::clone(&stop);
        let work = move || service.run(&listener, &is_stopped);
        let thread = thread::Builder::new().name("trigger-socket".to_owned()).spawn(work);
        Ok(Self { stop, thread: Some(thread.map_err(failed)?), _file: file })
    }

    /// Closes the socket and removes its file. No event arrives after it returns.
    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for TriggerServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            // The panic hook of the program has already reported a panic.
            let _ = thread.join();
        }
    }
}

/// `listen` comes last, so nobody can connect while the file is still open to other users.
fn open(path: &Path) -> io::Result<(UnixListener, SocketFile)> {
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, SocketFlags::CLOEXEC, None)?;
    bind(&socket, &SocketAddrUnix::new(path)?)?;
    let file = SocketFile::claim(path)?;
    // Some file systems have no access rights. The usual folder is closed to other users anyway.
    let _ = fs::set_permissions(path, Permissions::from_mode(0o600));
    set_socket_timeout(&socket, Timeout::Recv, Some(STOP_INTERVAL))?;
    listen(&socket, QUEUE)?;
    Ok((UnixListener::from(socket), file))
}

/// What the thread of the server does for the clients.
struct Service<F> {
    dispatcher: TriggerDispatcher,
    on_event: F,
    log: Arc<dyn ActivityLog>,
    /// The time that one client gets for its whole request.
    request_limit: Duration,
}

impl<F: FnMut(HotkeyEvent)> Service<F> {
    fn run(mut self, listener: &UnixListener, is_stopped: &AtomicBool) {
        while !is_stopped.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => self.serve(stream),
                // Nobody came within the interval.
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => {
                    self.report(&error);
                    thread::sleep(ERROR_PAUSE);
                }
            }
        }
    }

    fn serve(&mut self, stream: UnixStream) {
        let mut client = Client { stream, deadline: Instant::now() + self.request_limit };
        if let Err(error) = self.dispatcher.serve(&mut client, &mut self.on_event) {
            self.report(&error);
        }
    }

    fn report(&self, error: &io::Error) {
        self.log.error(&format!("IPC_EXC      | accept loop error: {}", error_text(error)));
    }
}

/// A connection that can be read until the deadline, however many pieces the request has.
struct Client {
    stream: UnixStream,
    deadline: Instant,
}

impl Read for Client {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buffer)
    }
}

impl Write for Client {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Receiver};

    use tempfile::TempDir;
    use tool_core::activity_log::Severity;
    use tool_core::hotkey_event::{Edge, Mode};

    use super::super::connection::connect;
    use super::super::protocol::exchange;
    use super::*;

    /// More than a request needs on the busiest computer.
    const PLENTY_OF_TIME: Duration = Duration::from_secs(60);
    /// For the tests that wait for its end. The other client in them has to manage within it.
    const SHORT_LIMIT: Duration = Duration::from_secs(2);

    #[derive(Default)]
    struct RecordedLog(Mutex<Vec<String>>);

    impl ActivityLog for RecordedLog {
        fn write(&self, _: Severity, line: &str) {
            self.0.lock().unwrap().push(line.to_owned());
        }
    }

    /// A server for the names `f21` (0, held) and `f17` (1, tapped) in a folder of its own.
    struct Setup {
        server: TriggerServer,
        path: PathBuf,
        events: Receiver<HotkeyEvent>,
        log: Arc<RecordedLog>,
        _lock: InstanceLock,
        _folder: TempDir,
    }

    fn start(request_limit: Duration) -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("whisper.sock");
        let lock = InstanceLock::acquire_for(path.clone()).unwrap();
        let mut dispatcher = TriggerDispatcher::new();
        dispatcher.bind("f21", Mode::Hold).unwrap();
        dispatcher.bind("f17", Mode::Toggle).unwrap();
        let (sender, events) = mpsc::channel();
        let log = Arc::new(RecordedLog::default());
        let on_event = move |event| sender.send(event).unwrap();
        let service = Service { dispatcher, on_event, log: log.clone(), request_limit };
        let server = TriggerServer::start_service(&lock, service).unwrap();
        Setup { server, path, events, log, _lock: lock, _folder: folder }
    }

    fn ask(path: &Path, request: &str) -> String {
        let mut server = connect(path).unwrap();
        // However busy the computer is.
        server.set_read_timeout(None).unwrap();
        exchange(&mut server, request).unwrap()
    }

    #[test]
    fn events_arrive_before_the_reply_and_in_order() {
        let setup = start(PLENTY_OF_TIME);
        for (request, reply, edge) in [
            ("press f21", "OK", Some(Edge::Press)),
            ("press f21", "OK already-pressed", None),
            ("release f21", "OK", Some(Edge::Release)),
        ] {
            assert_eq!(ask(&setup.path, request), reply);
            let expected = edge.map(|edge| HotkeyEvent { binding: 0, edge });
            assert_eq!(setup.events.try_recv().ok(), expected, "{request}");
        }
        let line = format!("IPC_LISTEN   | socket={}", setup.path.display());
        assert_eq!(*setup.log.0.lock().unwrap(), [line]);
    }

    #[test]
    fn only_the_user_can_connect() {
        let setup = start(PLENTY_OF_TIME);
        let mode = setup.path.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn the_file_disappears_with_the_server() {
        let setup = start(PLENTY_OF_TIME);
        setup.server.stop();
        assert!(!setup.path.exists());
        assert!(connect(&setup.path).is_err());
    }

    #[test]
    fn a_silent_client_does_not_block_the_others_forever() {
        let setup = start(SHORT_LIMIT);
        let silent = connect(&setup.path).unwrap();
        assert_eq!(ask(&setup.path, "tap f17"), "OK");
        drop(silent);
    }

    /// Every byte arrives in time, but the whole request does not.
    #[test]
    fn a_slow_client_is_cut_off() {
        let setup = start(SHORT_LIMIT);
        let mut slow = connect(&setup.path).unwrap();
        let cut_off = (0..600).any(|_| {
            thread::sleep(Duration::from_millis(50));
            slow.write_all(b"x").is_err()
        });
        assert!(cut_off);
        assert_eq!(ask(&setup.path, "tap f17"), "OK");
        let log = setup.log.0.lock().unwrap();
        assert_eq!(log[1..], ["IPC_EXC      | accept loop error: timed out"]);
    }

    #[test]
    fn a_running_program_keeps_its_socket() {
        let setup = start(PLENTY_OF_TIME);
        assert!(matches!(make_room(&setup.path), Err(ServerError::AlreadyRunning(_))));
        assert_eq!(ask(&setup.path, "tap f17"), "OK");
    }
}
