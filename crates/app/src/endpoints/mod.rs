//! Watching web addresses and telling when one of them fails.

mod file;
mod monitor;
mod schedule;

use std::time::Duration;

pub use monitor::EndpointMonitor;

/// Finds out whether a web address answers.
pub trait HttpProbe: Send + Sync {
    /// Only the status 200 is good, after all redirects. The error is `HTTP 404`, or it tells why no response came.
    ///
    /// `timeout` limits each step, for example the wait for the next piece of data.
    fn check(&self, url: &str, timeout: Duration) -> Result<(), String>;
}
