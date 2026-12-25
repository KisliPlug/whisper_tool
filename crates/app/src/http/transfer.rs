//! The transfer of a large file. After an interruption it goes on where it was.

use std::io::{self, Read, Write};
use std::time::Duration;

use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;
use ureq::Agent;
use ureq::http::{StatusCode, Uri};

use super::get;

/// The waiting times before the next attempts. A wireless network needs up to a minute to come back.
pub(super) const PAUSES: &[Duration] = &[
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
    Duration::from_secs(32),
];

/// A file on its way to the output.
pub(super) struct Transfer<'a> {
    pub(super) agent: Agent,
    pub(super) address: Uri,
    pub(super) output: &'a mut dyn Write,
    /// Takes the bytes so far and the bytes in all, or 0 when the server does not tell the size.
    pub(super) on_progress: &'a mut dyn FnMut(u64, u64),
}

/// Why a request has not delivered the whole rest.
enum Failure {
    /// What has arrived until then is good.
    Network(String),
    Output(String),
}

impl Transfer<'_> {
    /// Returns when the file is complete, cannot be fetched or the switch has been used. The last two are errors.
    pub(super) fn run(mut self, pauses: &[Duration], stop: &StopSwitch) -> Result<(), String> {
        let mut done = 0;
        // A server that has never sent anything is not asked again.
        let mut pauses_left = [].iter();
        loop {
            let done_before = done;
            let result = self.fetch_rest(&mut done);
            // When the size is not known, a closed connection looks like the end of the file.
            if stop.is_stopped() {
                return Err("stopped".to_owned());
            }
            let reason = match result {
                Ok(()) => return Ok(()),
                Err(Failure::Output(reason)) => return Err(reason),
                Err(Failure::Network(reason)) => reason,
            };
            if done > done_before {
                pauses_left = pauses.iter();
            }
            match pauses_left.next() {
                Some(pause) if !stop.wait(*pause) => {}
                _ => return Err(reason),
            }
        }
    }

    /// Asks once for everything that has not arrived yet. `done` counts what has.
    fn fetch_rest(&mut self, done: &mut u64) -> Result<(), Failure> {
        let network = |error: io::Error| Failure::Network(error_text(&error));
        let mut response = get(&self.agent, &self.address, *done).map_err(Failure::Network)?;
        let is_rest = response.status() == StatusCode::PARTIAL_CONTENT;
        let length = response.body().content_length();
        let size = length.map_or(0, |length| if is_rest { *done + length } else { length });
        let mut input = response.body_mut().as_reader();
        if !is_rest {
            // The server has begun with the first byte again.
            io::copy(&mut input.by_ref().take(*done), &mut io::sink()).map_err(network)?;
        }
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let count = input.read(&mut buffer).map_err(network)?;
            if count == 0 {
                return Ok(());
            }
            self.output.write_all(&buffer[..count]).map_err(|error| Failure::Output(error_text(&error)))?;
            *done += count as u64;
            (self.on_progress)(*done, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Instant;

    use super::super::HttpClient;
    use super::super::test_server::{DIGITS, TestServer, start_of_range};
    use super::super::tests::client;
    use super::*;

    /// Downloads a file with these pauses after interruptions and forgets the progress.
    fn download(
        server: &TestServer,
        path: &str,
        output: &mut dyn Write,
        pauses: &'static [Duration],
    ) -> Result<(), String> {
        let client = HttpClient { pauses, ..client() };
        client.download(&server.url(path), output, &mut |_, _| (), &StopSwitch::new())
    }

    /// Which part of the file each request has asked for.
    fn starts(server: &TestServer, count: usize) -> Vec<Option<usize>> {
        server.take_requests(count).iter().map(|request| start_of_range(request)).collect()
    }

    struct FullDisk;

    impl Write for FullDisk {
        fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Every piece of data is good for another pause.
    #[test]
    fn an_interrupted_download_goes_on() {
        let server = TestServer::start();
        let expected =
            [("/interrupted", vec![None, Some(4), Some(8)]), ("/without-range", vec![None, Some(4)])];
        for (path, expected) in expected {
            let mut content = Vec::new();
            assert_eq!(download(&server, path, &mut content, &[Duration::ZERO]), Ok(()), "{path}");
            assert_eq!(content, DIGITS.as_bytes(), "{path}");
            assert_eq!(starts(&server, expected.len()), expected, "{path}");
        }
    }

    #[test]
    fn the_progress_is_about_the_whole_file() {
        let server = TestServer::start();
        let client = HttpClient { pauses: &[Duration::ZERO], ..client() };
        let mut progress = Vec::new();
        let mut on_progress = |done, size| progress.push((done, size));
        let url = server.url("/interrupted");
        client.download(&url, &mut Vec::new(), &mut on_progress, &StopSwitch::new()).unwrap();
        assert_eq!(progress, [(4, 10), (8, 10), (10, 10)]);
    }

    #[test]
    fn a_download_that_gets_no_further_is_given_up() {
        let server = TestServer::start();
        assert!(download(&server, "/cut", &mut Vec::new(), &[Duration::ZERO; 3]).is_err());
        assert_eq!(starts(&server, 4), [None, Some(4), Some(4), Some(4)]);
    }

    #[test]
    fn a_second_attempt_needs_a_reason_for_hope() {
        let server = TestServer::start();
        for path in ["/404", "/drop"] {
            assert!(download(&server, path, &mut Vec::new(), &[Duration::ZERO; 3]).is_err(), "{path}");
            assert_eq!(starts(&server, 1), [None], "{path}: the server has never sent anything");
        }
        assert!(download(&server, "/interrupted", &mut FullDisk, &[Duration::ZERO; 3]).is_err());
        assert_eq!(starts(&server, 1), [None], "the disk is full");
    }

    #[test]
    fn a_stop_ends_the_pause() {
        const LONG: Duration = Duration::from_secs(60);
        let server = TestServer::start();
        let client = HttpClient { pauses: &[LONG], ..client() };
        let stop = StopSwitch::new();
        let mut on_progress = |_, _| {
            let stop = stop.clone();
            thread::spawn(move || {
                // Until then the connection is gone.
                thread::sleep(Duration::from_millis(100));
                stop.stop();
            });
        };
        let started = Instant::now();
        assert!(client.download(&server.url("/cut"), &mut Vec::new(), &mut on_progress, &stop).is_err());
        assert!(started.elapsed() < LONG);
        assert_eq!(starts(&server, 1), [None]);
    }
}
