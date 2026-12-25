//! Protection against programs that jump into the foreground, through a setting of Windows.

mod reports;
mod system;

use std::cmp::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use thiserror::Error;
use tool_core::activity_log::ActivityLog;
use tool_core::focus_guard::{FocusGuard, FocusReport};
use tool_core::mutex::lock;

use crate::system_calls::SystemCalls;

/// All times are in milliseconds, like in the setting itself.
const PROTECTED: u32 = 600_000;
const WINDOWS_DEFAULT: u32 = 200_000;

/// Do not use it on a thread with windows. A change is announced to all windows, and that can take a while.
pub fn focus_guard(log: Arc<dyn ActivityLog>) -> Box<dyn FocusGuard> {
    Box::new(FocusLock::new(SystemCalls, log))
}

/// For how long after the last input of the user no program may take the foreground by itself.
///
/// Errors are the last error of the system.
trait LockTimeout {
    fn read(&self) -> Result<u32, u32>;

    fn write(&self, timeout: u32) -> Result<(), u32>;

    /// Makes this program the one that got the last input. Windows lets only that one write.
    fn simulate_input(&self);
}

#[derive(Debug, Error, PartialEq, Eq)]
enum FocusLockError {
    #[error("SystemParametersInfo(GET) failed, LastError={0}")]
    Read(u32),
    #[error("SystemParametersInfo(SET, {timeout}) failed, LastError={last_error}.{}", explain(*.last_error))]
    Write { timeout: u32, last_error: u32 },
}

fn explain(last_error: u32) -> &'static str {
    match last_error {
        0 => " Windows can reject this call when the process is not allowed to change the foreground window.",
        _ => "",
    }
}

/// What the setting was when the protection was switched on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Unprotected {
        timeout: u32,
    },
    /// Our own value: an earlier run has ended without a chance to put the former one back.
    Leftover,
    /// More than our value. It protects as well, and it belongs to somebody else.
    Foreign {
        timeout: u32,
    },
}

impl Found {
    fn new(timeout: u32) -> Self {
        match timeout.cmp(&PROTECTED) {
            Ordering::Less => Self::Unprotected { timeout },
            Ordering::Equal => Self::Leftover,
            Ordering::Greater => Self::Foreign { timeout },
        }
    }

    /// What to write when the user switches the protection off.
    const fn value_when_off(self) -> u32 {
        match self {
            Self::Unprotected { timeout } => timeout,
            // The former value is not known, or it would protect as well.
            Self::Leftover | Self::Foreign { .. } => WINDOWS_DEFAULT,
        }
    }

    /// What to write at the end of the program, if anything.
    const fn value_at_exit(self) -> Option<u32> {
        match self {
            Self::Unprotected { .. } | Self::Leftover => Some(self.value_when_off()),
            Self::Foreign { .. } => None,
        }
    }
}

struct FocusLock<S> {
    system: S,
    log: Arc<dyn ActivityLog>,
    /// `None` while the protection is off. The mutex covers the check and the change.
    found: Mutex<Option<Found>>,
}

impl<S: LockTimeout> FocusLock<S> {
    fn new(system: S, log: Arc<dyn ActivityLog>) -> Self {
        Self { system, log, found: Mutex::new(None) }
    }

    fn found(&self) -> MutexGuard<'_, Option<Found>> {
        // It changes in one step, so a panic cannot leave it half changed.
        lock(&self.found)
    }

    fn switch_on(&self, state: &mut Option<Found>) -> Result<Found, FocusLockError> {
        if let Some(found) = *state {
            return Ok(found);
        }
        let found = Found::new(self.read()?);
        if matches!(found, Found::Unprotected { .. }) {
            self.write(PROTECTED)?;
        }
        *state = Some(found);
        Ok(found)
    }

    /// Returns the value before the change. After an error the protection counts as on, so it can be
    /// switched off later.
    fn switch_off(&self, state: &mut Option<Found>, timeout: u32) -> Result<u32, FocusLockError> {
        let before = self.read()?;
        self.write(timeout)?;
        *state = None;
        Ok(before)
    }

    /// Returns whether it has changed anything: a value that somebody else has set meanwhile stays.
    fn put_back(&self, state: &mut Option<Found>, timeout: u32) -> Result<bool, FocusLockError> {
        let is_ours = self.read()? == PROTECTED;
        if is_ours {
            self.write(timeout)?;
        }
        *state = None;
        Ok(is_ours)
    }

    fn read(&self) -> Result<u32, FocusLockError> {
        self.system.read().map_err(FocusLockError::Read)
    }

    fn write(&self, timeout: u32) -> Result<(), FocusLockError> {
        let write = || {
            let result = self.system.write(timeout);
            result.map_err(|last_error| FocusLockError::Write { timeout, last_error })
        };
        write().or_else(|refusal| {
            self.log.warning(&format!("FOCUS_LOCK   | trying again: {refusal}"));
            self.system.simulate_input();
            write()
        })
    }
}

impl<S: LockTimeout + Send + Sync> FocusGuard for FocusLock<S> {
    fn enable(&self) -> FocusReport {
        match self.switch_on(&mut self.found()) {
            Ok(found) => reports::enabled_at_start(found),
            Err(error) => FocusReport::enable_at_start_failed(error),
        }
    }

    fn toggle(&self) -> FocusReport {
        let mut state = self.found();
        let result = match *state {
            None => self.switch_on(&mut state).map(reports::enabled),
            Some(found) => {
                let after = found.value_when_off();
                self.switch_off(&mut state, after).map(|before| reports::disabled(before, after))
            }
        };
        result.unwrap_or_else(FocusReport::toggle_failed)
    }

    fn restore(&self) -> Option<FocusReport> {
        let mut state = self.found();
        let timeout = (*state)?.value_at_exit()?;
        match self.put_back(&mut state, timeout) {
            Ok(has_changed) => has_changed.then(FocusReport::restored_at_exit),
            Err(error) => Some(FocusReport::restore_failed(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tool_core::activity_log::Severity;
    use tool_core::notification::Notification;
    use tool_fixtures::{Case, replay};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETFOREGROUNDLOCKTIMEOUT, SPI_SETFOREGROUNDLOCKTIMEOUT,
    };

    use super::*;
    use crate::recorded_system::{Trace, logged};

    const FOREIGN: u32 = i32::MAX as u32;

    #[derive(Default)]
    struct Setting {
        timeout: u32,
        last_error: u32,
        /// Which of the calls fail. The first one has the number 1.
        failing_reads: Vec<usize>,
        failing_writes: Vec<usize>,
        /// In the form of the recording.
        calls: Vec<Value>,
    }

    fn simulated_input() -> Value {
        json!("input")
    }

    impl Setting {
        /// Returns whether the call succeeds.
        fn call(&mut self, action: u32, value: &Value) -> bool {
            let number = 1 + self.calls.iter().filter(|call| call["action"] == action).count();
            let is_read = action == SPI_GETFOREGROUNDLOCKTIMEOUT;
            let failing = if is_read { &self.failing_reads } else { &self.failing_writes };
            let succeeds = !failing.contains(&number);
            self.calls.push(json!({"action": action, "pvParam": value, "ok": succeeds}));
            succeeds
        }

        fn written(&self) -> Vec<&Value> {
            let writes = self.calls.iter().filter(|call| call["action"] == SPI_SETFOREGROUNDLOCKTIMEOUT);
            writes.map(|call| &call["pvParam"]).collect()
        }
    }

    impl LockTimeout for Arc<Mutex<Setting>> {
        fn read(&self) -> Result<u32, u32> {
            let mut setting = self.lock().unwrap();
            let succeeds = setting.call(SPI_GETFOREGROUNDLOCKTIMEOUT, &json!("out DWORD"));
            if succeeds { Ok(setting.timeout) } else { Err(setting.last_error) }
        }

        fn write(&self, timeout: u32) -> Result<(), u32> {
            let mut setting = self.lock().unwrap();
            if !setting.call(SPI_SETFOREGROUNDLOCKTIMEOUT, &json!(timeout)) {
                return Err(setting.last_error);
            }
            setting.timeout = timeout;
            Ok(())
        }

        fn simulate_input(&self) {
            self.lock().unwrap().calls.push(simulated_input());
        }
    }

    struct Scene {
        setting: Arc<Mutex<Setting>>,
        trace: Trace,
        lock: FocusLock<Arc<Mutex<Setting>>>,
    }

    impl Scene {
        fn new(setting: Setting) -> Self {
            let (setting, trace) = (Arc::new(Mutex::new(setting)), Trace::default());
            let lock = FocusLock::new(Arc::clone(&setting), Arc::new(trace.clone()));
            Self { setting, trace, lock }
        }

        fn with_timeout(timeout: u32) -> Self {
            Self::new(Setting { timeout, ..Setting::default() })
        }

        fn setting(&self) -> MutexGuard<'_, Setting> {
            self.setting.lock().unwrap()
        }

        fn is_on(&self) -> bool {
            self.lock.found().is_some()
        }

        fn toggle(&self) -> String {
            self.lock.toggle().log_line
        }

        fn play(&self, operation: &str) -> Option<FocusReport> {
            match operation {
                "ensure_locked" => Some(self.lock.enable()),
                "toggle" | "unlock" => Some(self.lock.toggle()),
                "restore_if_locked" => self.lock.restore(),
                "is_locked" => None,
                _ => panic!("cannot play {operation}"),
            }
        }
    }

    /// What the recorded program wrote to its log.
    fn recorded_line(operation: &str, was_on: bool, result: &Value) -> Option<String> {
        let values = &result["ok"];
        Some(match (operation, result["error"]["message"].as_str()) {
            ("ensure_locked", Some(error)) => format!("FOCUS_ERROR  | auto-enable failed: {error}"),
            (_, Some(error)) => format!("FOCUS_ERROR  | toggle failed: {error}"),
            ("ensure_locked", None) if values[2] == true => {
                format!("FOCUS_LOCK   | AUTO | adopted existing timeout={}ms", values[1])
            }
            ("ensure_locked", None) => {
                format!("FOCUS_LOCK   | AUTO | prev_timeout={}ms new_timeout={}ms", values[0], values[1])
            }
            ("toggle", None) if values[0] == true => {
                format!("FOCUS_LOCK   | ON  | prev_timeout={}ms new_timeout={}ms", values[1], values[2])
            }
            ("toggle", None) => {
                format!("FOCUS_LOCK   | OFF | prev_timeout={}ms restored={}ms", values[1], values[2])
            }
            ("unlock", None) => {
                format!("FOCUS_LOCK   | OFF | prev_timeout={}ms restored={}ms", values[0], values[1])
            }
            ("restore_if_locked", None) if was_on => "FOCUS_LOCK   | auto-restored on exit".to_owned(),
            _ => return None,
        })
    }

    /// The setting of a case. A call that failed is tried again here and fails again.
    fn recorded_setting(input: &Value) -> Setting {
        let number = |value: &Value| value.as_u64().unwrap() as u32;
        let first = |list: &Value| list[0].as_u64().map(|number| number as usize);
        Setting {
            timeout: number(&input["initial_ms"]),
            last_error: input.get("last_error").map(number).unwrap_or_default(),
            failing_reads: first(&input["fail_get"]).into_iter().collect(),
            failing_writes: first(&input["fail_set"]).into_iter().flat_map(|call| [call, call + 1]).collect(),
            calls: Vec::new(),
        }
    }

    fn recorded_calls(case: &Case) -> Vec<Value> {
        let mut calls = Vec::new();
        for call in case.output["spi_calls"].as_array().unwrap() {
            let call = json!({"action": call["action"], "pvParam": call["pvParam"], "ok": call["ok"]});
            if call["action"] == SPI_SETFOREGROUNDLOCKTIMEOUT && call["ok"] == false {
                calls.extend([call.clone(), simulated_input()]);
            }
            calls.push(call);
        }
        calls
    }

    const CHANGED: &[(usize, &str)] = &[
        (2, "a foreign value is left alone at the end"),
        (5, "a former value of 0 is reported as 0"),
        (8, "a foreign value is not replaced by a lower one"),
        (9, "a value from an earlier run is recognized also when the user presses the key"),
        (10, "nobody can switch off what is not on"),
        (12, "nobody can switch on what is on, except at the start"),
    ];

    #[test]
    fn the_setting_changes_as_recorded() {
        replay(env!("CARGO_MANIFEST_DIR"), "focus_lock", CHANGED, |case| {
            let name = &case.input["name"];
            let scene = Scene::new(recorded_setting(&case.input));
            for result in case.output["results"].as_array().unwrap() {
                let operation = result["op"].as_str().unwrap();
                let expected = recorded_line(operation, scene.is_on(), result);
                let line = scene.play(operation).map(|report| report.log_line);
                assert_eq!(line, expected, "{name}");
                assert_eq!(scene.is_on(), result["locked_after"], "{name}: {operation}");
            }
            assert_eq!(scene.setting().calls, recorded_calls(&case), "{name}");
            assert_eq!(scene.setting().timeout, case.output["final_timeout_ms"], "{name}");
        });
    }

    #[test]
    fn a_refused_change_succeeds_after_an_input() {
        const INVALID_PARAMETER: u32 = 87;
        let setting = Setting {
            timeout: WINDOWS_DEFAULT,
            last_error: INVALID_PARAMETER,
            failing_writes: vec![2],
            ..Setting::default()
        };
        let scene = Scene::new(setting);
        scene.lock.enable();
        assert_eq!(scene.lock.restore(), Some(FocusReport::restored_at_exit()));
        assert_eq!(scene.setting().timeout, WINDOWS_DEFAULT);
        assert_eq!(scene.setting().calls.iter().filter(|call| **call == simulated_input()).count(), 1);
        let refusal = "FOCUS_LOCK   | trying again: SystemParametersInfo(SET, 200000) failed, LastError=87.";
        assert_eq!(scene.trace.entries(), [logged("WARNING", refusal)]);
    }

    #[test]
    fn a_foreign_value_changes_only_when_the_user_asks_for_it() {
        let scene = Scene::with_timeout(FOREIGN);
        let line = format!("FOCUS_LOCK   | AUTO | kept existing timeout={FOREIGN}ms");
        assert_eq!(scene.lock.enable().log_line, line);
        assert_eq!(scene.lock.restore(), None);
        assert_eq!(scene.setting().timeout, FOREIGN);
        let line = format!("FOCUS_LOCK   | OFF | prev_timeout={FOREIGN}ms restored={WINDOWS_DEFAULT}ms");
        assert_eq!(scene.toggle(), line);
        assert_eq!(scene.setting().written(), [WINDOWS_DEFAULT]);
    }

    #[test]
    fn a_value_that_somebody_else_sets_later_stays() {
        let scene = Scene::with_timeout(WINDOWS_DEFAULT);
        scene.lock.enable();
        scene.setting().timeout = FOREIGN;
        assert_eq!(scene.lock.restore(), None);
        assert_eq!(scene.setting().timeout, FOREIGN);
        assert!(!scene.is_on());
    }

    #[test]
    fn a_value_from_an_earlier_run_is_recognized() {
        let scene = Scene::with_timeout(PROTECTED);
        assert_eq!(scene.toggle(), "FOCUS_LOCK   | ON  | adopted existing timeout=600000ms");
        assert_eq!(scene.toggle(), "FOCUS_LOCK   | OFF | prev_timeout=600000ms restored=200000ms");
        assert_eq!(scene.setting().written(), [WINDOWS_DEFAULT]);
    }

    #[test]
    fn a_second_start_reports_the_same() {
        let scene = Scene::with_timeout(0);
        assert_eq!(scene.lock.enable(), scene.lock.enable());
        assert_eq!(scene.toggle(), "FOCUS_LOCK   | OFF | prev_timeout=600000ms restored=0ms");
    }

    #[test]
    fn the_user_is_told_what_has_changed() {
        let success = |title: &str, message: &str| {
            Notification::success(title, message).with_subject("Feature", "focus-lock")
        };
        let scene = Scene::with_timeout(WINDOWS_DEFAULT);
        let on = success("Focus Lock Enabled", "Foreground lock timeout changed from 200000ms to 600000ms.");
        let at_start = on.clone().with_detail("Auto-enabled on startup.");
        let off =
            success("Focus Lock Disabled", "Foreground lock timeout restored from 600000ms to 200000ms.");
        assert_eq!(scene.lock.enable().notification, Some(at_start));
        assert_eq!(scene.lock.toggle().notification, Some(off));
        assert_eq!(scene.lock.toggle().notification, Some(on));
        assert_eq!(scene.lock.restore().unwrap().notification, None);
        for (timeout, message) in [
            (
                PROTECTED,
                "Protection was already active from a previous session. \
                 This run adopted it and will restore it cleanly on exit.",
            ),
            (FOREIGN, "Foreground lock timeout is already 2147483647ms. Nothing was changed."),
        ] {
            let notification = Scene::with_timeout(timeout).lock.toggle().notification;
            assert_eq!(notification, Some(success("Focus Lock Enabled", message)));
        }
    }

    #[test]
    fn the_user_is_told_about_a_failure() {
        let failure = |message: &str| {
            Some(Notification::failure("Focus Lock Failed", message).with_subject("Feature", "focus-lock"))
        };
        let scene = Scene::new(Setting { failing_reads: vec![1, 2], ..Setting::default() });
        let report = scene.lock.enable();
        assert_eq!(report.severity, Severity::Error);
        let message = "Could not auto-enable focus lock. See activity.log for details.";
        assert_eq!(report.notification, failure(message));
        let message = "Could not toggle focus lock. See activity.log for details.";
        assert_eq!(scene.lock.toggle().notification, failure(message));
    }

    #[test]
    fn a_failure_at_the_end_goes_only_to_the_log() {
        let setting = Setting { failing_writes: vec![2, 3], last_error: 5, ..Setting::default() };
        let scene = Scene::new(setting);
        scene.lock.enable();
        let log_line = "EXIT_ERROR   | focus_lock.restore_if_locked failed: \
                        SystemParametersInfo(SET, 0) failed, LastError=5."
            .to_owned();
        let expected = FocusReport { severity: Severity::Error, log_line, notification: None };
        assert_eq!(scene.lock.restore(), Some(expected));
        assert!(scene.is_on());
    }
}
