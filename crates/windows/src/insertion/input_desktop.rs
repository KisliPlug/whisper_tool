//! The desktop on which key strokes have an effect.

use tool_core::activity_log::ActivityLog;

/// A handle to a desktop, a set of windows with an input of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DesktopId(pub(super) isize);

/// Errors are the last error of the system.
pub(super) trait DesktopCalls {
    /// The desktop of this thread.
    fn current_desktop(&self) -> Option<DesktopId>;

    /// The desktop that the user sees. The handle has to be closed.
    fn open_input_desktop(&self) -> Result<DesktopId, u32>;

    fn move_thread_to(&self, desktop: DesktopId) -> Result<(), u32>;

    fn close_desktop(&self, desktop: DesktopId);

    fn desktop_name(&self, desktop: DesktopId) -> Option<String>;

    fn receives_input(&self, desktop: DesktopId) -> bool;
}

/// Keeps a thread on the desktop that the user sees.
///
/// It can change while the program runs, for example when a remote session is continued at the console.
/// Keys from a thread that stays behind go nowhere, and nothing reports it.
#[derive(Default)]
pub(super) struct InputDesktop {
    /// The handle that the thread uses. It must stay open until another one has taken its place.
    in_use: Option<DesktopId>,
}

impl InputDesktop {
    /// Failures are only logged. Usually the desktop has not changed, and the keys arrive all the same.
    pub(super) fn follow(&mut self, system: &impl DesktopCalls, log: &dyn ActivityLog) {
        let previous = system.current_desktop();
        let current = match system.open_input_desktop() {
            Ok(desktop) => desktop,
            Err(last_error) => {
                log.warning(&format!("DESKTOP      | OpenInputDesktop failed last_error={last_error}"));
                return;
            }
        };
        if let Err(last_error) = system.move_thread_to(current) {
            log.warning(&format!(
                "DESKTOP      | SetThreadDesktop failed last_error={last_error} current={} target={}",
                name(system, previous),
                name(system, Some(current)),
            ));
            system.close_desktop(current);
            return;
        }
        // The names do not tell: two different desktops can both be called `Default`.
        if !previous.is_some_and(|desktop| system.receives_input(desktop)) {
            log.info(&format!(
                "DESKTOP      | rebound thread current={} -> input={}",
                name(system, previous),
                name(system, Some(current)),
            ));
        }
        if let Some(unused) = self.in_use.replace(current) {
            system.close_desktop(unused);
        }
    }
}

fn name(system: &impl DesktopCalls, desktop: Option<DesktopId>) -> String {
    match desktop {
        Some(desktop) => system.desktop_name(desktop).unwrap_or_else(|| "<?>".to_owned()),
        None => "<null>".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::recorded_system::{RecordedSystem, load, recorded_trace};

    const NOT_REPLAYED: &[(usize, &str)] = &[
        (1, "a new handle never has the number of one that is still open"),
        (7, "no call can raise an exception"),
    ];

    #[test]
    fn the_input_desktop_is_followed_as_recorded() {
        for case in load("attach_input_desktop") {
            if NOT_REPLAYED.iter().any(|(index, _)| *index == case.index) {
                continue;
            }
            let system = RecordedSystem::new(&case.input);
            InputDesktop::default().follow(&system, &system.trace);
            assert_eq!(system.trace.entries(), recorded_trace(&case), "{}", case.input["name"]);
        }
    }

    #[test]
    fn only_a_change_is_reported() {
        let system = RecordedSystem::new(&json!({"is_input_desktop_known": true}));
        InputDesktop::default().follow(&system, &system.trace);
        assert_eq!(system.trace.count("SetThreadDesktop"), 1);
        assert!(system.trace.entries().iter().all(|entry| entry.get("log").is_none()));
    }

    /// The first desktop belongs to the process. The recorded program left all the others open.
    #[test]
    fn handles_are_closed_when_the_next_one_is_in_use() {
        let system = RecordedSystem::new(&json!({}));
        let mut desktop = InputDesktop::default();
        for _ in 0..3 {
            desktop.follow(&system, &system.trace);
        }
        let entries = system.trace.entries();
        let closed: Vec<_> = entries
            .iter()
            .filter(|entry| entry["call"] == "CloseDesktop")
            .map(|entry| &entry["args"])
            .collect();
        assert_eq!(closed, [&json!([900]), &json!([901])]);
    }
}
