//! HTTP requests: checks of web addresses and downloads.

mod proxy;
#[cfg(test)]
mod test_server;
mod transfer;

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use rustls::crypto::{CryptoProvider, ring};
use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;
use ureq::config::AutoHeaderValue;
use ureq::http::{Response, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, Error};

use self::proxy::Proxies;
use self::transfer::{PAUSES, Transfer};
use crate::endpoints::HttpProbe;

/// The name under which the checked servers know this program. All others see the name of the HTTP library.
const PROBE_NAME: &str = "whisper-endpoint-monitor/1.0";

/// How long the server of a download may be silent.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// Uses the proxy and the certificates of the system.
pub struct HttpClient {
    proxies: Proxies,
    /// The waiting times after interruptions of a download.
    pauses: &'static [Duration],
}

impl HttpClient {
    /// Reads the proxy settings. Later changes have no effect.
    pub fn new() -> Self {
        Self { proxies: Proxies::of_the_system(), pauses: PAUSES }
    }

    /// Fetches a file, also over a connection that breaks from time to time. Returns when it is complete, cannot be
    /// fetched or the switch has been used. The last two are errors.
    ///
    /// `on_progress` takes the bytes so far and the bytes in all, or 0 when the server does not tell the size. Then
    /// nobody notices when the server cuts the file off.
    pub fn download(
        &self,
        url: &str,
        output: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64, u64),
        stop: &StopSwitch,
    ) -> Result<(), String> {
        let address = address(url)?;
        let agent = self.agent(&address, AutoHeaderValue::Default, DOWNLOAD_TIMEOUT)?;
        let connections = agent.clone();
        // This also ends the wait for a server that is silent.
        stop.on_stop(move || connections.shutdown());
        Transfer { agent, address, output, on_progress }.run(self.pauses, stop)
    }

    /// `name` is what the server gets to know about the client. The limit is for each step of a request, for example
    /// the wait for the next piece of data.
    fn agent(&self, address: &Uri, name: AutoHeaderValue, limit: Duration) -> Result<Agent, String> {
        let proxy = self.proxies.for_address(address)?;
        let tls = TlsConfig::builder()
            .unversioned_rustls_crypto_provider(cryptography())
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .user_agent(name)
            .accept_encoding("identity")
            .http_status_as_error(false)
            .max_redirects_will_error(false)
            .max_idle_connections(0)
            .timeout_connect(Some(limit))
            .timeout_per_read(Some(limit))
            .timeout_per_write(Some(limit))
            .proxy(proxy)
            .tls_config(tls)
            .build();
        Ok(config.into())
    }
}

impl Default for HttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpProbe for HttpClient {
    fn check(&self, url: &str, timeout: Duration) -> Result<(), String> {
        let address = address(url)?;
        get(&self.agent(&address, PROBE_NAME.into(), timeout)?, &address, 0).map(drop)
    }
}

/// Without an explicit choice the first `https` request would panic.
#[expect(deprecated, reason = "lacks post-quantum algorithms, but the alternative takes minutes to build")]
fn cryptography() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

/// Follows redirects. Every status but 200 is an error, for example `HTTP 404`.
///
/// `start` is the number of bytes at the beginning that nobody needs any more. The answer has the status 206 when the
/// server leaves them out.
fn get(agent: &Agent, address: &Uri, start: u64) -> Result<Response<Body>, String> {
    /// A redirect without a target. The library does not publish the kind of this error.
    const NO_TARGET: &str = "missing a location header";

    let request = || {
        let request = agent.get(address).header("Connection", "close");
        if start > 0 { request.header("Range", format!("bytes={start}-")) } else { request }
    };
    let answer = match request().call() {
        // The error does not contain the status, so the server has to tell it once more.
        Err(Error::Protocol(error)) if error.to_string() == NO_TARGET => {
            request().config().max_redirects(0).build().call()
        }
        answer => answer,
    };
    let response = answer.map_err(|error| match error {
        Error::Io(error) => error_text(&error),
        other => other.to_string(),
    })?;
    match response.status().as_u16() {
        200 => Ok(response),
        206 if start > 0 => Ok(response),
        status => Err(format!("HTTP {status}")),
    }
}

/// Refuses a port like 99999. `ureq` would ignore it and ask whoever listens on port 80 or 443.
fn address(url: &str) -> Result<Uri, String> {
    let address = url.parse::<Uri>().map_err(|error| error.to_string())?;
    let has_impossible_port = address.authority().is_some_and(|authority| {
        // `http://host:` means the usual port.
        let without_port = authority.as_str().trim_end_matches(':').ends_with(authority.host());
        authority.port().is_none() && !without_port
    });
    if has_impossible_port { Err("no such port".to_owned()) } else { Ok(address) }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;
    use std::time::Instant;

    use serde_json::{Value, json};

    use super::test_server::{FILE_SIZE, PATIENCE, TestServer};
    use super::*;

    /// Requests with another outcome than before.
    const CHANGED: &[(usize, &str)] = &[
        (20, "a server that redirects to itself is asked 11 times instead of 5"),
        (22, "a server that redirects without a target is asked twice"),
        (32, "letters outside of ASCII are sent to the server"),
        (35, "an impossible address fails like any other. It used to end the checks of all endpoints"),
    ];

    /// A proxy would not reach the server of the test. An interrupted download is given up at once.
    pub(super) fn client() -> HttpClient {
        HttpClient { proxies: Proxies::None, pauses: &[] }
    }

    #[test]
    fn recorded_requests_have_the_same_outcome() {
        let server = TestServer::start();
        let cases =
            tool_fixtures::document(env!("CARGO_MANIFEST_DIR"), "endpoint_request_status")["cases"].take();
        // The last case is about the headers.
        let (_, cases) = cases.as_array().unwrap().split_last().unwrap();
        for (index, case) in cases.iter().enumerate() {
            let port = if case["id"] == "connection refused" { closed_port() } else { server.port() };
            let url = case["input"]["url"].as_str().unwrap().replace("<port>", &port.to_string());
            let limit = if case["id"] == "/slow" { Duration::from_secs(2) } else { PATIENCE };
            let outcome = match client().check(&url, limit) {
                Ok(()) => json!({"ok": true, "status": 200}),
                Err(detail) => {
                    assert!(!detail.is_empty(), "case {index}");
                    let status = detail.strip_prefix("HTTP ").map(|status| status.parse::<u16>().unwrap());
                    json!({"ok": false, "status": status})
                }
            };
            let recorded_requests = case["requests_seen_by_server"].as_array().unwrap();
            let requests = server.take_requests(recorded_requests.len());
            let requests: Vec<_> = requests.into_iter().map(|mut lines| lines.remove(0)).collect();
            let as_before = outcome["ok"] == case["output"]["ok"]
                && outcome["status"] == case["output"]["status"]
                && requests == *recorded_requests;
            let change = CHANGED.iter().find(|(changed, _)| *changed == index);
            assert_eq!(as_before, change.is_none(), "case {index}: {outcome}, {requests:?}, {change:?}");
        }
    }

    /// Nobody listens there any more.
    fn closed_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn a_check_introduces_itself_as_before() {
        let server = TestServer::start();
        client().check(&server.url("/200"), PATIENCE).unwrap();
        let request = server.take_requests(1).remove(0);
        let recorded =
            tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "endpoint_request_status").pop().unwrap();
        assert_eq!(request[0], recorded.output["request_line"]);
        for header in recorded.output["headers"].as_array().unwrap() {
            let header = format!("{}: {}", text(&header[0]), text(&header[1])).to_lowercase();
            let header = header.replace("<port>", &server.port().to_string());
            assert!(request.iter().any(|line| line.to_lowercase() == header), "{header} in {request:?}");
        }
    }

    fn text(value: &Value) -> &str {
        value.as_str().unwrap()
    }

    #[test]
    fn a_redirect_without_a_target_is_an_answer() {
        let server = TestServer::start();
        assert_eq!(client().check(&server.url("/r-none"), PATIENCE), Err("HTTP 302".to_owned()));
    }

    #[test]
    fn an_impossible_port_is_not_replaced() {
        for url in ["http://127.0.0.1:99999/", "http://127.0.0.1:abc/", "http://name@[::1]:65536"] {
            assert_eq!(address(url), Err("no such port".to_owned()), "{url}");
        }
        for host in ["127.0.0.1", "host:", "name:80@host", "[::1]", "[::1]:", "[::1]:65535"] {
            assert!(address(&format!("http://{host}/")).is_ok(), "{host}");
        }
    }

    #[test]
    fn a_download_reports_its_progress() {
        let server = TestServer::start();
        let mut content = Vec::new();
        let mut progress = Vec::new();
        let mut on_progress = |done, size| progress.push((done, size));
        client().download(&server.url("/file"), &mut content, &mut on_progress, &StopSwitch::new()).unwrap();
        assert_eq!(content.len(), FILE_SIZE);
        assert!(content.iter().all(|byte| *byte == b'x'));
        assert!(progress.is_sorted());
        let size = FILE_SIZE as u64;
        assert_eq!(progress.last(), Some(&(size, size)));
        assert!(progress.iter().all(|(_, of)| *of == size));
    }

    /// It still sends some name, because there are servers that refuse a client without one.
    #[test]
    fn a_download_does_not_tell_the_name_of_this_program() {
        let server = TestServer::start();
        client().download(&server.url("/file"), &mut Vec::new(), &mut |_, _| (), &StopSwitch::new()).unwrap();
        let request = server.take_requests(1).remove(0).join("\n").to_lowercase();
        assert!(request.contains("user-agent: ") && !request.contains("whisper"), "{request}");
    }

    #[test]
    fn a_download_that_is_not_complete_is_an_error() {
        let server = TestServer::start();
        let download = |path| {
            let mut content = Vec::new();
            client().download(&server.url(path), &mut content, &mut |_, _| (), &StopSwitch::new())
        };
        assert_eq!(download("/404"), Err("HTTP 404".to_owned()));
        assert!(download("/cut").is_err());
        assert_eq!(download("/without-size"), Ok(()));
    }

    #[test]
    fn a_stop_ends_the_wait_for_data() {
        let server = TestServer::start();
        for path in ["/stalled", "/stalled-without-size"] {
            let stop = StopSwitch::new();
            // The first piece of data has arrived, and there will be no second one.
            let mut on_progress = |_, _| {
                let stop = stop.clone();
                thread::spawn(move || stop.stop());
            };
            let started = Instant::now();
            let result = client().download(&server.url(path), &mut Vec::new(), &mut on_progress, &stop);
            assert!(result.is_err(), "{path}");
            assert!(started.elapsed() < DOWNLOAD_TIMEOUT, "{path}: the stop had no effect");
        }
    }

    #[test]
    fn nothing_is_downloaded_after_a_stop() {
        let server = TestServer::start();
        let stop = StopSwitch::new();
        stop.stop();
        let result = client().download(&server.url("/file"), &mut Vec::new(), &mut |_, _| (), &stop);
        assert!(result.is_err());
        assert!(server.take_requests(0).is_empty());
    }
}
