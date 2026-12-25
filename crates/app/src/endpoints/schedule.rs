//! When which endpoint is checked.

use std::collections::HashMap;
use std::time::Instant;

use super::file::Endpoint;

/// The next check of each endpoint. An endpoint with another name or address is a new one.
#[derive(Default)]
pub(super) struct Schedule {
    next: HashMap<(String, String), Instant>,
}

impl Schedule {
    /// The endpoints whose time has come, each of them once. Their next check is one interval after `now`.
    ///
    /// Endpoints that are not listed any more are forgotten.
    pub(super) fn take_due<'a>(&mut self, now: Instant, endpoints: &'a [Endpoint]) -> Vec<&'a Endpoint> {
        let mut due = Vec::new();
        for endpoint in endpoints {
            let next = self.next.entry((endpoint.name.clone(), endpoint.url.clone())).or_insert(now);
            if *next <= now {
                *next = now + endpoint.interval;
                due.push(endpoint);
            }
        }
        self.next.retain(|(name, url), _| {
            endpoints.iter().any(|endpoint| endpoint.name == *name && endpoint.url == *url)
        });
        due
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{Value, json};

    use super::*;

    /// The recorded clock counts seconds from here.
    struct Timeline(Instant);

    impl Timeline {
        fn at(&self, seconds: &Value) -> Instant {
            self.0 + Duration::from_secs_f64(seconds.as_f64().unwrap())
        }
    }

    fn list(value: &Value) -> &[Value] {
        value.as_array().unwrap()
    }

    fn endpoints(value: &Value) -> Vec<Endpoint> {
        list(value).iter().map(Endpoint::recorded).collect()
    }

    fn check_steps(input: &Value, output: &Value) {
        let timeline = Timeline(Instant::now());
        let mut schedule = Schedule::default();
        assert_eq!(list(&input["steps"]).len(), list(output).len());
        for (step, expected) in list(&input["steps"]).iter().zip(list(output)) {
            let endpoints = endpoints(&step["endpoints"]);
            let due = schedule.take_due(timeline.at(&expected["pass_started"]), &endpoints);
            let due: Vec<_> = due.iter().map(|endpoint| endpoint.url.as_str()).collect();
            let checked: Vec<_> = list(&expected["checked"]).iter().map(|check| &check["url"]).collect();
            assert_eq!(due, checked, "{expected}");

            let next = list(&expected["next_due"]).iter().map(|next| {
                let (name, url) = next["key"].as_str().unwrap().split_once('\n').unwrap();
                ((name.to_owned(), url.to_owned()), timeline.at(&next["due"]))
            });
            let next: HashMap<_, _> = next.collect();
            assert_eq!(schedule.next, next, "{expected}");
        }
    }

    /// A pass, a pause, the next pass, for almost half an hour. Each check takes a moment.
    fn check_timeline(input: &Value, output: &Value) {
        let endpoints = endpoints(&input["endpoints"]);
        let seconds = |name: &str| Duration::from_secs_f64(input[name].as_f64().unwrap());
        let start = Instant::now();
        let mut schedule = Schedule::default();
        let mut now = start;
        let mut checks = Vec::new();
        for _ in 0..input["passes"].as_u64().unwrap() {
            for endpoint in schedule.take_due(now, &endpoints) {
                checks.push(json!([(now - start).as_secs_f64(), endpoint.url]));
                now += seconds("request_seconds");
            }
            now += seconds("wait_between_passes");
        }
        assert_eq!(json!(checks), output["checks_at_offset"]);
    }

    #[test]
    fn recorded_passes_check_the_same_endpoints() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "endpoint_schedule") {
            if case.input.get("steps").is_some() {
                check_steps(&case.input, &case.output);
            } else {
                check_timeline(&case.input, &case.output);
            }
        }
    }
}
