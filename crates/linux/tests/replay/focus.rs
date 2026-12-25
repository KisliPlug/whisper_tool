//! The focus lock with simulated versions of Hyprland.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};
use tool_core::activity_log::Severity;
use tool_core::focus_guard::{FocusGuard, FocusReport};
use tool_core::notification::Notification;
use tool_fixtures::Case;
use tool_linux::CompositorFocusGuard;

use crate::replay::support::{
    Call, ScriptedTools, list, load, prints, recorded_answer, recorded_calls, replay, texts,
};

const OPTION: &str = "misc:focus_on_activate";
const LOCK: &str = "hl.config({ misc = { focus_on_activate = false } })";
const UNLOCK: &str = "hl.config({ misc = { focus_on_activate = true } })";
const ONLY_LUA: &str = "eval is only supported with the lua config manager";

/// `hyprctl` of a version of Hyprland. `option` decides whether programs may take the focus.
fn hyprland(version: &str, option: &Arc<AtomicBool>) -> Arc<ScriptedTools> {
    let (version, option) = (version.to_owned(), Arc::clone(option));
    ScriptedTools::new(&["hyprctl"], move |call| {
        let request: Vec<_> = call.command[1..].iter().map(String::as_str).collect();
        prints(answer(&version, &option, &request))
    })
}

fn answer(version: &str, option: &AtomicBool, request: &[&str]) -> String {
    let set = |value: bool| {
        option.store(value, Ordering::SeqCst);
        "ok\n".to_owned()
    };
    let has_lua = version != "0.54";
    let value = option.load(Ordering::SeqCst);
    match request {
        ["getoption", OPTION, "-j"] if has_lua => json!({"option": OPTION, "bool": value}).to_string(),
        ["getoption", OPTION, "-j"] => json!({"option": OPTION, "int": i32::from(value)}).to_string(),
        ["eval", LOCK] if has_lua => set(false),
        ["eval", UNLOCK] if has_lua => set(true),
        ["eval", _] if !has_lua => ONLY_LUA.to_owned(),
        ["keyword", OPTION, "false"] if !has_lua => set(false),
        ["keyword", OPTION, "true"] if !has_lua => set(true),
        ["keyword", ..] if version == "0.57" => "unknown request\n".to_owned(),
        ["keyword", ..] => "keyword can't work with non-legacy parsers. Use eval.\n".to_owned(),
        other => panic!("unexpected request {other:?}"),
    }
}

/// The recorded lock worked only with 0.54, and only when the option was on. With the option off the
/// newer versions were left alone. Every version has to behave like these two.
#[test]
fn every_version_is_locked_and_restored() {
    let cases = load("focus_lock");
    let versions = cases.iter().filter(|case| case.input["hyprland"].is_string());
    for Case { index, input, .. } in versions {
        let is_on = input["focus_on_activate"] == true;
        let model = if is_on { "0.54" } else { "0.55 lua" };
        let example = json!({"hyprland": model, "focus_on_activate": is_on, "steps": input["steps"]});
        let example = cases.iter().find(|case| case.input == example).unwrap();

        let option = Arc::new(AtomicBool::new(is_on));
        let tools = hyprland(input["hyprland"].as_str().unwrap(), &option);
        let guard = CompositorFocusGuard::new(tools.clone());
        for (step, expected) in texts(&input["steps"]).into_iter().zip(list(&example.output)) {
            match step {
                "ensure" => drop(guard.enable()),
                "toggle" => drop(guard.toggle()),
                "restore" => drop(guard.restore()),
                "external on" => option.store(true, Ordering::SeqCst),
                // The lock does not tell its state. The other steps show it.
                "is_locked" => {}
                other => panic!("unknown step {other}"),
            }
            let value = option.load(Ordering::SeqCst);
            assert_eq!(value, expected["focus_on_activate"], "case {index}, after {step}");
        }
        let only_asks = tools.calls.all().iter().all(|call| call.command[1] == "getoption");
        assert_eq!(only_asks, !is_on || input["steps"][0] == "restore", "case {index}");
    }
}

fn report(log_line: &str, notification: Notification) -> FocusReport {
    let severity = if notification.succeeded { Severity::Info } else { Severity::Error };
    let notification = Some(notification.with_subject("Feature", "focus-lock"));
    FocusReport { severity, log_line: log_line.to_owned(), notification }
}

fn failure(log_line: &str, message: &str) -> FocusReport {
    report(log_line, Notification::failure("Focus Lock Failed", message))
}

/// At the end of the program nobody reads a popup any more.
fn at_the_end(severity: Severity, log_line: &str) -> FocusReport {
    FocusReport { severity, log_line: log_line.to_owned(), notification: None }
}

#[test]
fn the_reports_tell_what_has_changed() {
    let guard = CompositorFocusGuard::new(hyprland("0.55 lua", &Arc::new(AtomicBool::new(true))));
    let message = "Programs can no longer take the focus by themselves.";
    let enabled = Notification::success("Focus Lock Enabled", message);
    let at_start = enabled.clone().with_detail("Auto-enabled on startup.");
    let line = "FOCUS_LOCK   | AUTO | prev_timeout=1ms new_timeout=0ms";
    assert_eq!(guard.enable(), report(line, at_start));
    let message = "Programs can take the focus by themselves again.";
    let disabled = Notification::success("Focus Lock Disabled", message);
    assert_eq!(guard.toggle(), report("FOCUS_LOCK   | OFF | prev_timeout=0ms restored=1ms", disabled));
    assert_eq!(guard.toggle(), report("FOCUS_LOCK   | ON  | prev_timeout=1ms new_timeout=0ms", enabled));
    let restored = at_the_end(Severity::Info, "FOCUS_LOCK   | auto-restored on exit");
    assert_eq!(guard.restore(), Some(restored));
    assert_eq!(guard.restore(), None);
}

#[test]
fn the_reports_tell_that_nothing_had_to_be_changed() {
    let guard = CompositorFocusGuard::new(hyprland("0.54", &Arc::new(AtomicBool::new(false))));
    let message = "Hyprland already keeps programs from taking the focus. Nothing had to be changed.";
    let enabled = Notification::success("Focus Lock Enabled", message);
    let at_start = enabled.clone().with_detail("Auto-enabled on startup.");
    assert_eq!(guard.enable(), report("FOCUS_LOCK   | AUTO | adopted existing timeout=0ms", at_start));
    let message = "Nothing had to be changed: Hyprland itself keeps programs from taking the focus.";
    let disabled = Notification::success("Focus Lock Disabled", message);
    assert_eq!(guard.toggle(), report("FOCUS_LOCK   | OFF | prev_timeout=0ms restored=0ms", disabled));
    assert_eq!(guard.toggle(), report("FOCUS_LOCK   | ON  | prev_timeout=0ms new_timeout=0ms", enabled));
    assert_eq!(guard.restore(), None);
}

#[test]
fn without_hyprland_there_is_no_lock() {
    let guard = CompositorFocusGuard::new(ScriptedTools::new(&[], |_| prints("")));
    let reason = format!("hyprctl getoption {OPTION} failed: the program is not installed");
    let message = "Focus lock needs Hyprland, which does not answer. See activity.log for details.";
    let line = format!("FOCUS_ERROR  | auto-enable failed: {reason}");
    assert_eq!(guard.enable(), failure(&line, message));
    assert_eq!(guard.toggle(), failure(&format!("FOCUS_ERROR  | toggle failed: {reason}"), message));
    assert_eq!(guard.restore(), None);
}

/// A guard whose changes are accepted as long as `accepts` is true.
fn moody_hyprland(accepts: &Arc<AtomicBool>) -> CompositorFocusGuard {
    let accepts = Arc::clone(accepts);
    CompositorFocusGuard::new(ScriptedTools::new(&["hyprctl"], move |call| {
        prints(match call.command[1].as_str() {
            "getoption" => r#"{"bool": true}"#,
            _ if accepts.load(Ordering::SeqCst) => "ok",
            _ => "unknown request\n",
        })
    }))
}

#[test]
fn a_refused_lock_is_reported() {
    let guard = moody_hyprland(&Arc::new(AtomicBool::new(false)));
    let line = format!(
        "FOCUS_ERROR  | auto-enable failed: hyprctl eval {LOCK} failed: unknown request; \
         hyprctl keyword {OPTION} false failed: unknown request"
    );
    let message = "Could not auto-enable focus lock. See activity.log for details.";
    assert_eq!(guard.enable(), failure(&line, message));
    assert_eq!(guard.restore(), None);
}

#[test]
fn a_refused_unlock_is_tried_again_at_the_end() {
    let accepts = Arc::new(AtomicBool::new(true));
    let guard = moody_hyprland(&accepts);
    assert_eq!(guard.enable().severity, Severity::Info);

    accepts.store(false, Ordering::SeqCst);
    let reason = format!(
        "hyprctl eval {UNLOCK} failed: unknown request; \
         hyprctl keyword {OPTION} true failed: unknown request"
    );
    let message = "Could not toggle focus lock. See activity.log for details.";
    assert_eq!(guard.toggle(), failure(&format!("FOCUS_ERROR  | toggle failed: {reason}"), message));
    let line = format!("EXIT_ERROR   | focus_lock.restore_if_locked failed: {reason}");
    assert_eq!(guard.restore(), Some(at_the_end(Severity::Error, &line)));

    accepts.store(true, Ordering::SeqCst);
    assert_eq!(guard.restore().unwrap().severity, Severity::Info);
    assert_eq!(guard.restore(), None);
}

/// The value of the option that the lock sees, in the recorded form.
fn value_seen(input: &Value) -> (Option<&'static str>, Vec<Call>) {
    let recorded = input["hyprctl"].clone();
    let tools = ScriptedTools::new(&texts(&input["tools"]), move |call| match call.command[1].as_str() {
        "getoption" => recorded_answer(&recorded),
        _ => prints("ok"),
    });
    let report = CompositorFocusGuard::new(tools.clone()).enable();
    let value = match report.severity {
        Severity::Error => None,
        _ if report.log_line.contains("adopted") => Some("0"),
        _ => Some("1"),
    };
    (value, tools.calls.all())
}

#[test]
fn the_option_is_read_as_recorded() {
    const CHANGED: &[(usize, &str)] = &[
        (2, "newer versions answer with a truth value, which can be read now"),
        (3, "the same"),
        (4, "the option never has a text as its value"),
        (6, "the same"),
    ];
    replay("hyprctl_get", CHANGED, |Case { index, input, output }| {
        let (value, calls) = value_seen(&input);
        assert_eq!(value, output["returned"].as_str(), "case {index}");
        assert_eq!(calls.first(), recorded_calls(&output["calls"]).first(), "case {index}");
    });
    let cases = load("hyprctl_get");
    for (index, expected) in [(2, Some("0")), (3, Some("1")), (4, None), (6, None)] {
        assert_eq!(value_seen(&cases[index].input).0, expected, "case {index}");
    }
}

#[test]
fn only_the_answer_ok_means_success() {
    const NOW_REFUSED: &[(usize, &str)] =
        &[(1, "the exit code is 0, but the answer is an error message"), (2, "the same")];
    for Case { index, input, output } in load("hyprctl_set") {
        let recorded = input["hyprctl"].clone();
        let tools = ScriptedTools::new(&texts(&input["tools"]), move |call| match call.command[1].as_str() {
            "getoption" => prints(r#"{"int": 1}"#),
            "eval" => prints(ONLY_LUA),
            _ => recorded_answer(&recorded),
        });
        let report = CompositorFocusGuard::new(tools.clone()).enable();
        let is_refused = NOW_REFUSED.iter().any(|(refused, _)| *refused == index);
        let expected = output["returned"] == true && !is_refused;
        assert_eq!(report.severity == Severity::Info, expected, "case {index}: {}", report.log_line);
        let mut calls = tools.calls.all();
        calls.retain(|call| call.command[1] == "keyword");
        assert_eq!(calls, recorded_calls(&output["calls"]), "case {index}");
    }
}
