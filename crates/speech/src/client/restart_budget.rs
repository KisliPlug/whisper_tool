//! How often a process may be started again.

use std::time::{Duration, Instant};

/// Remembers the last crashes. Too many of them mean that one more start would not help.
#[derive(Debug, Default)]
pub(super) struct RestartBudget {
    crashes: Vec<Instant>,
    /// Restarts in a row that have failed.
    failed_restarts: usize,
}

impl RestartBudget {
    const PERIOD: Duration = Duration::from_secs(60);
    const CRASHES: usize = 5;
    /// A start can take so long that no more than a few of them fit into the period.
    const FAILED_RESTARTS: usize = 5;

    pub(super) fn record_crash(&mut self, now: Instant) {
        self.crashes.retain(|earlier| now.duration_since(*earlier) < Self::PERIOD);
        self.crashes.push(now);
    }

    pub(super) fn record_failed_restart(&mut self, now: Instant) {
        self.failed_restarts += 1;
        self.record_crash(now);
    }

    pub(super) fn record_success(&mut self) {
        self.failed_restarts = 0;
    }

    pub(super) fn is_exhausted(&self) -> bool {
        self.crashes.len() > Self::CRASHES || self.failed_restarts >= Self::FAILED_RESTARTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_crashes_a_minute_are_forgiven() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "restart_budget") {
            let start = Instant::now();
            let mut budget = RestartBudget::default();
            let times = case.input["exit_times_s"].as_array().unwrap();
            let allowed: Vec<bool> = times
                .iter()
                .map(|seconds| {
                    budget.record_crash(start + Duration::from_secs_f64(seconds.as_f64().unwrap()));
                    !budget.is_exhausted()
                })
                .collect();
            assert_eq!(serde_json::json!(allowed), case.output["allowed"], "case {}", case.index);
        }
    }

    /// How many failed restarts it takes until nothing is tried any more. There are 15 s between them, so the
    /// period never contains enough of them.
    fn patience(after_each: fn(&mut RestartBudget)) -> Option<u32> {
        let (start, mut budget) = (Instant::now(), RestartBudget::default());
        (1..=20).find(|number| {
            budget.record_failed_restart(start + Duration::from_secs(15) * *number);
            after_each(&mut budget);
            budget.is_exhausted()
        })
    }

    #[test]
    fn restarts_that_always_fail_come_to_an_end() {
        assert_eq!(patience(|_| {}), Some(5));
        assert_eq!(patience(RestartBudget::record_success), None);
    }
}
