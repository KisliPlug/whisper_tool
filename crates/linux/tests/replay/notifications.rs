//! Popups through `notify-send`.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tool_core::activity_log::Severity;
use tool_core::notification::{Notification, Notifier};
use tool_fixtures::Case;
use tool_linux::DesktopNotifier;
use tool_os::command::{CommandRunner, OutputMode};

use crate::replay::support::{
    Call, Log, ScriptedTools, list, load, recorded_calls, replay, stuck_tools, text,
};

fn recorded_popup(call: &Value) -> Notification {
    let optional = |name: &str| call[name].as_str().map(str::to_owned);
    let seconds = |milliseconds: f64| milliseconds / 1000.0;
    Notification {
        title: text(&call["title"]).to_owned(),
        message: text(&call["message"]).to_owned(),
        succeeded: call["ok"] == true,
        subject_label: optional("subject_label"),
        subject: optional("subject"),
        detail: optional("detail"),
        lifetime: call["ttl_ms"].as_f64().map(seconds).map(Duration::from_secs_f64),
    }
}

/// Shows a recorded popup. Returns the call of the tool and the line in the log.
fn show(input: &Value) -> (Option<Call>, Option<(Severity, String)>) {
    let tools = ScriptedTools::recorded(input);
    let log = Arc::new(Log::default());
    let notifier = DesktopNotifier::new(tools.clone(), log.clone());
    notifier.show(recorded_popup(&input["call"]));
    if tools.is_available("notify-send") {
        // They are shown one after another, so the first popup is done when the second one arrives.
        notifier.show(Notification::success("", ""));
        tools.calls.wait_for(2);
    }
    (tools.calls.all().into_iter().next(), log.all().into_iter().next())
}

/// Now the texts follow a mark that ends the options, and what the tool prints goes to the log.
fn with_changes(mut call: Call) -> Call {
    call.command.insert(7, "--".to_owned());
    Call { output: OutputMode::Capture, ..call }
}

const CHANGED: &[(usize, &str)] = &[
    (12, "a time cannot be negative"),
    (13, "the body is shown as it is, although the service understands markup"),
    (14, "the body is shown as it is, although the tool replaces sequences with a backslash"),
    (20, "a failure of the tool is logged"),
];

#[test]
fn popups_are_sent_with_the_recorded_calls() {
    replay("notify_event", CHANGED, |Case { index, input, output }| {
        let (call, line) = show(&input);
        let expected = recorded_calls(&output["calls"]).pop().map(with_changes);
        assert_eq!(call, expected, "case {index}");
        assert_eq!(line.is_some(), !list(&output["log"]).is_empty(), "case {index}: {line:?}");
    });
}

#[test]
fn the_body_is_shown_as_it_is() {
    let cases = load("notify_event");
    let title_and_body = |index: usize| show(&cases[index].input).0.unwrap().command.split_off(8);
    assert_eq!(title_and_body(13), ["a & b", "&lt;b&gt;x&lt;/b&gt; &amp; y"]);
    assert_eq!(title_and_body(14), ["T", r"a\\nb"]);
}

#[test]
fn a_failure_of_the_tool_is_logged() {
    let cases = load("notify_event");
    let line = |index: usize| show(&cases[index].input).1.unwrap();
    let expected = "notify-send failed: the program did not finish in time";
    assert_eq!(line(19), (Severity::Warning, expected.to_owned()));
    assert_eq!(line(20), (Severity::Warning, "notify-send failed: exit code 1".to_owned()));
}

#[test]
fn the_end_does_not_wait_for_a_service_that_hangs() {
    let (tools, release) = stuck_tools(&["notify-send"]);
    let notifier = DesktopNotifier::new(tools.clone(), Arc::new(Log::default()));
    notifier.show(Notification::success("Ready", ""));
    tools.calls.wait_for(1);
    drop(notifier);
    drop(release);
}
