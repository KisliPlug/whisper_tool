//! A server on this computer for the tests of the client.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

/// Size of `/file`.
pub(super) const FILE_SIZE: usize = 300_000;

/// Content of `/interrupted` and `/without-range`.
pub(super) const DIGITS: &str = "0123456789";

/// Long enough for a busy computer.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);

/// The lines of a request.
type Request = Vec<String>;

pub(super) struct TestServer {
    port: u16,
    requests: Receiver<Request>,
}

impl TestServer {
    /// Answers until the test program ends.
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || {
            for connection in listener.incoming() {
                let requests = sender.clone();
                // An error means that the client has hung up. Some tests want that.
                thread::spawn(move || connection.and_then(|connection| serve(&connection, &requests)));
            }
        });
        Self { port, requests }
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// The requests since the last call. Waits for `count` of them: a client that gives up may be faster than the
    /// server.
    pub(super) fn take_requests(&self, count: usize) -> Vec<Request> {
        let expected = (0..count).map_while(|_| self.requests.recv_timeout(PATIENCE).ok());
        let mut requests: Vec<_> = expected.collect();
        requests.extend(self.requests.try_iter());
        requests
    }
}

/// The first byte that a request asks for, when it does not want the whole file.
pub(super) fn start_of_range(request: &[String]) -> Option<usize> {
    let range =
        request.iter().find_map(|line| line.to_lowercase().strip_prefix("range: ").map(str::to_owned))?;
    Some(range.strip_prefix("bytes=").unwrap().strip_suffix('-').unwrap().parse().unwrap())
}

fn serve(mut connection: &TcpStream, requests: &Sender<Request>) -> io::Result<()> {
    let mut input = BufReader::new(connection);
    if !input.fill_buf()?.starts_with(b"G") {
        // Not `GET`, but the beginning of an encrypted connection.
        return Ok(());
    }
    let mut request = Request::new();
    for line in input.lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        request.push(line);
    }
    let path = request[0].split(' ').nth(1).unwrap_or_default().to_owned();
    let start = start_of_range(&request);
    // Fails when the test is over.
    let _ = requests.send(request);
    connection.write_all(answer(&path, start).as_bytes())?;
    if ["/slow", "/stalled", "/stalled-without-size"].contains(&path.as_str()) {
        // Until the client hangs up.
        connection.read_to_end(&mut Vec::new())?;
    }
    Ok(())
}

/// Everything that the server sends. Afterwards it closes the connection.
fn answer(path: &str, start: Option<usize>) -> String {
    match path {
        "/slow" | "/drop" => String::new(),
        "/garbage" => "not http at all\r\n\r\n".to_owned(),
        "/r301" => redirect(301, "/200"),
        "/r302" => redirect(302, "/200"),
        "/r303" => redirect(303, "/404"),
        "/r307" => redirect(307, "/200"),
        "/r308" => redirect(308, "/200"),
        "/loop" => redirect(302, "/loop"),
        "/r-ftp" => redirect(302, "ftp://127.0.0.1/x"),
        "/r-none" => response(302, "Content-Length: 0", ""),
        "/file" => response(200, &format!("Content-Length: {FILE_SIZE}"), &"x".repeat(FILE_SIZE)),
        "/cut" | "/stalled" => response(200, "Content-Length: 10", "half"),
        "/interrupted" => next_digits(start),
        "/without-range" if start.is_some() => response(200, "Content-Length: 10", DIGITS),
        "/without-range" => response(200, "Content-Length: 10", &DIGITS[..4]),
        "/without-size" => response(200, "Connection: close", "all of it"),
        "/stalled-without-size" => response(200, "Connection: close", "half"),
        "/204" | "/304" => response(path[1..].parse().unwrap(), "Content-Length: 0", ""),
        _ => response(path[1..].parse().unwrap_or(404), "Content-Length: 4", "body"),
    }
}

/// Promises the whole rest and sends four bytes.
fn next_digits(start: Option<usize>) -> String {
    let rest = &DIGITS[start.unwrap_or(0)..];
    let status = if start.is_some() { 206 } else { 200 };
    response(status, &format!("Content-Length: {}", rest.len()), &rest[..rest.len().min(4)])
}

fn redirect(status: u16, target: &str) -> String {
    response(status, &format!("Location: {target}\r\nContent-Length: 0"), "")
}

fn response(status: u16, headers: &str, body: &str) -> String {
    format!("HTTP/1.1 {status} Test\r\n{headers}\r\n\r\n{body}")
}
