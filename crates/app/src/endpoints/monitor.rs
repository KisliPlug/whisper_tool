//! The thread that checks the endpoints.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::notification::{Notification, Notifier};
use tool_core::stop_switch::StopSwitch;

use super::HttpProbe;
use super::file::{self, Endpoint};
use super::schedule::Schedule;

/// How soon a change of the file is noticed.
const PAUSE: Duration = Duration::from_secs(1);
const POPUP_LIFETIME: Duration = Duration::from_secs(8);

/// Checks the endpoints of a file until it is stopped.
pub struct EndpointMonitor {
    stop: StopSwitch,
}

impl EndpointMonitor {
    /// The file may be missing. It is read again and again, so a change needs no restart.
    pub fn start(
        file: PathBuf,
        probe: Arc<dyn HttpProbe>,
        notifier: Arc<dyn Notifier>,
        log: Arc<dyn ActivityLog>,
    ) -> io::Result<Self> {
        let stop = StopSwitch::new();
        let watch = Watch {
            file,
            probe,
            notifier,
            log,
            stop: stop.clone(),
            schedule: Schedule::default(),
            reported: Vec::new(),
        };
        thread::Builder::new().name("endpoint-monitor".to_owned()).spawn(move || watch.run())?;
        Ok(Self { stop })
    }

    /// Returns at once. A request that waits for its server right now is the last one.
    pub fn stop(&self) {
        self.stop.stop();
    }
}

/// What the thread works with.
struct Watch {
    file: PathBuf,
    probe: Arc<dyn HttpProbe>,
    notifier: Arc<dyn Notifier>,
    log: Arc<dyn ActivityLog>,
    stop: StopSwitch,
    schedule: Schedule,
    /// The present problems of the file. They are already in the log.
    reported: Vec<(Severity, String)>,
}

impl Watch {
    fn run(mut self) {
        self.log.info(&format!("ENDPOINTS    | monitor started config={}", self.file.display()));
        loop {
            self.pass(Instant::now());
            if self.stop.wait(PAUSE) {
                break;
            }
        }
        self.log.info("ENDPOINTS    | monitor stopped");
    }

    /// Reads the file and checks the endpoints whose time has come, one after another.
    fn pass(&mut self, now: Instant) {
        let file = match file::read(&self.file) {
            Ok(file) => file,
            Err(reason) => {
                return self.report(vec![(Severity::Error, format!("monitor loop failed: {reason}"))]);
            }
        };
        self.report(file.warnings.into_iter().map(|warning| (Severity::Warning, warning)).collect());
        if !file.enabled {
            return;
        }
        for endpoint in self.schedule.take_due(now, &file.endpoints) {
            if self.stop.is_stopped() {
                return;
            }
            self.check(endpoint, file.timeout);
        }
    }

    /// Problems of the file reach the log when they appear, not again with every pass.
    fn report(&mut self, problems: Vec<(Severity, String)>) {
        if self.reported == problems {
            return;
        }
        for (severity, problem) in &problems {
            self.log.write(*severity, &format!("ENDPOINTS    | {problem}"));
        }
        self.reported = problems;
    }

    fn check(&self, endpoint: &Endpoint, timeout: Duration) {
        let started = Instant::now();
        let result = self.probe.check(&endpoint.url, timeout);
        let (severity, line) = log_line(endpoint, &result, started.elapsed());
        self.log.write(severity, &line);
        if let Err(detail) = result {
            self.notifier.show(failure(endpoint, &detail));
        }
    }
}

fn log_line(endpoint: &Endpoint, result: &Result<(), String>, elapsed: Duration) -> (Severity, String) {
    let Endpoint { name, url, .. } = endpoint;
    let elapsed = elapsed.as_millis();
    let facts = |status| format!("name={name} status={status} elapsed_ms={elapsed} url={url}");
    match result {
        Ok(()) => (Severity::Info, format!("ENDPOINT_OK  | {}", facts("200"))),
        Err(detail) => {
            let facts = facts(status(detail).unwrap_or("None"));
            (Severity::Warning, format!("ENDPOINT_BAD | {facts} detail={detail}"))
        }
    }
}

fn failure(endpoint: &Endpoint, detail: &str) -> Notification {
    let message = match status(detail) {
        Some(_) => format!("Expected HTTP 200, got {detail}."),
        None => "No response from endpoint.".to_owned(),
    };
    Notification::failure("Endpoint Check Failed", message)
        .with_subject("Endpoint", &endpoint.name)
        .with_detail(&endpoint.url)
        .with_lifetime(POPUP_LIFETIME)
}

/// The number in `HTTP 404`. There is none when the server has not answered.
fn status(detail: &str) -> Option<&str> {
    detail.strip_prefix("HTTP ").filter(|status| status.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Receiver, Sender};

    use serde_json::Value;
    use tempfile::TempDir;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(20);

    type Answer = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

    /// Stands for the network, the log and the popups. Tells the test what happens, in this order.
    struct World {
        events: Sender<String>,
        answer: Answer,
    }

    impl HttpProbe for World {
        fn check(&self, url: &str, timeout: Duration) -> Result<(), String> {
            self.events.send(format!("request {url} {timeout:?}")).unwrap();
            (self.answer)(url)
        }
    }

    impl ActivityLog for World {
        fn write(&self, _severity: Severity, line: &str) {
            // What follows depends on the speed of this computer.
            let line = line.split(" elapsed_ms=").next().unwrap();
            self.events.send(line.to_owned()).unwrap();
        }
    }

    impl Notifier for World {
        fn show(&self, notification: Notification) {
            self.events.send(format!("popup {}", notification.message)).unwrap();
        }
    }

    struct Fixture {
        folder: TempDir,
        watch: Watch,
        events: Receiver<String>,
    }

    impl Fixture {
        fn new(answer: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let (sender, events) = mpsc::channel();
            let world = Arc::new(World { events: sender, answer: Box::new(answer) });
            let watch = Watch {
                file: folder.path().join("endpoints.json"),
                probe: world.clone(),
                notifier: world.clone(),
                log: world,
                stop: StopSwitch::new(),
                schedule: Schedule::default(),
                reported: Vec::new(),
            };
            Self { folder, watch, events }
        }

        fn write(&self, content: &str) {
            fs::write(self.folder.path().join("endpoints.json"), content).unwrap();
        }

        /// What happens in a pass.
        fn pass(&mut self, now: Instant) -> Vec<String> {
            self.watch.pass(now);
            self.events.try_iter().collect()
        }
    }

    #[test]
    fn recorded_checks_are_reported_the_same_way() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "endpoint_check") {
            let endpoint = Endpoint::recorded(&case.input["endpoint"]);
            let detail = case.input["detail"].as_str().unwrap();
            let result = if case.input["ok"] == true { Ok(()) } else { Err(detail.to_owned()) };

            let recorded = &case.output["log"][0];
            let severity = if recorded["level"] == "INFO" { Severity::Info } else { Severity::Warning };
            let line = recorded["message"].as_str().unwrap();
            // Not the time of the input: the recording rounded 0.02 s to 19 ms.
            let elapsed = line.split(" elapsed_ms=").nth(1).unwrap().split(' ').next().unwrap();
            let elapsed = Duration::from_millis(elapsed.parse().unwrap());
            assert_eq!(log_line(&endpoint, &result, elapsed), (severity, line.to_owned()));

            let popup = case.output["show_event"].as_array().unwrap().first().map(notification);
            assert_eq!(result.err().map(|detail| failure(&endpoint, &detail)), popup, "case {}", case.index);
        }
    }

    fn notification(fields: &Value) -> Notification {
        let text = |name: &str| fields[name].as_str().unwrap().to_owned();
        Notification {
            title: text("title"),
            message: text("message"),
            succeeded: fields["ok"] == true,
            subject_label: Some(text("subject_label")),
            subject: Some(text("subject")),
            detail: Some(text("detail")),
            lifetime: Some(Duration::from_millis(fields["ttl_ms"].as_u64().unwrap())),
        }
    }

    #[test]
    fn every_failure_shows_a_popup_and_the_checks_go_on() {
        let mut fixture = Fixture::new(|url| match url {
            "http://good" => Ok(()),
            "http://[::1/" => Err("invalid address".to_owned()),
            _ => Err("HTTP 404".to_owned()),
        });
        fixture.write(
            r#"{"enabled": true, "request_timeout_seconds": 2, "default_interval_minutes": 3, "endpoints": [
                {"name": "A", "url": "http://[::1/"}, {"name": "B", "url": "http://lost"},
                {"name": "C", "url": "http://good"}]}"#,
        );
        let expected = [
            "request http://[::1/ 2s",
            "ENDPOINT_BAD | name=A status=None",
            "popup No response from endpoint.",
            "request http://lost 2s",
            "ENDPOINT_BAD | name=B status=404",
            "popup Expected HTTP 200, got HTTP 404.",
            "request http://good 2s",
            "ENDPOINT_OK  | name=C status=200",
        ];
        let start = Instant::now();
        assert_eq!(fixture.pass(start), expected);
        assert_eq!(fixture.pass(start + Duration::from_secs(179)), [""; 0]);
        assert_eq!(fixture.pass(start + Duration::from_mins(3)), expected);
    }

    #[test]
    fn a_change_of_the_file_needs_no_restart() {
        let mut fixture = Fixture::new(|_| Ok(()));
        let start = Instant::now();
        let mut pass = |seconds, content| {
            fixture.write(content);
            fixture.pass(start + Duration::from_secs(seconds)).len()
        };
        let enabled = r#"{"enabled": true, "endpoints": [{"url": "http://a"}]}"#;
        assert_eq!(pass(0, enabled), 2);
        // The time of the next check survives a pause.
        assert_eq!(pass(1, r#"{"enabled": false, "endpoints": [{"url": "http://a"}]}"#), 0);
        assert_eq!(pass(2, enabled), 0);
        assert_eq!(pass(3, r#"{"enabled": true, "endpoints": [{"url": "http://b"}]}"#), 2);
    }

    #[test]
    fn a_problem_of_the_file_is_logged_when_it_appears() {
        let mut fixture = Fixture::new(|_| Ok(()));
        let now = Instant::now();
        let number = r#"{"enabled": false, "endpoints": [5]}"#;
        let warning = ["ENDPOINTS    | ignored non-object endpoint entry: 5"];
        fixture.write(number);
        assert_eq!(fixture.pass(now), warning);
        assert_eq!(fixture.pass(now), [""; 0]);

        fixture.write("{");
        let events = fixture.pass(now);
        assert!(
            events.len() == 1 && events[0].starts_with("ENDPOINTS    | monitor loop failed: "),
            "{events:?}"
        );
        assert_eq!(fixture.pass(now), [""; 0]);

        fixture.write(number);
        assert_eq!(fixture.pass(now), warning);
        fixture.write("{}");
        assert_eq!(fixture.pass(now), [""; 0]);
        fixture.write(number);
        assert_eq!(fixture.pass(now), warning);
    }

    #[test]
    fn a_stop_ends_the_pass_after_the_running_request() {
        let stop = StopSwitch::new();
        let switch = stop.clone();
        let mut fixture = Fixture::new(move |_| {
            switch.stop();
            Ok(())
        });
        fixture.watch.stop = stop;
        fixture.write(r#"{"enabled": true, "endpoints": [{"url": "http://a"}, {"url": "http://b"}]}"#);
        assert_eq!(
            fixture.pass(Instant::now()),
            ["request http://a 8s", "ENDPOINT_OK  | name=http://a status=200"]
        );
    }

    #[test]
    fn stopping_does_not_wait_for_a_request() {
        let (answer, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        let fixture = Fixture::new(move |_| wait.lock().unwrap().recv().unwrap());
        fixture.write(r#"{"enabled": true, "endpoints": [{"url": "http://a"}]}"#);
        let Watch { file, probe, notifier, log, .. } = fixture.watch;
        let monitor = EndpointMonitor::start(file.clone(), probe, notifier, log).unwrap();
        let next_event = || fixture.events.recv_timeout(LIMIT).unwrap();
        assert_eq!(next_event(), format!("ENDPOINTS    | monitor started config={}", file.display()));
        assert_eq!(next_event(), "request http://a 8s");

        // The request ends after this call has returned, otherwise the test would hang here.
        monitor.stop();
        answer.send(Ok(())).unwrap();
        assert_eq!(next_event(), "ENDPOINT_OK  | name=http://a status=200");
        assert_eq!(next_event(), "ENDPOINTS    | monitor stopped");
    }
}
