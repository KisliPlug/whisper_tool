//! Pasting: the copy, the window, the keys, and the pauses in between.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tool_core::activity_log::Severity;
use tool_core::clipboard::Clipboard;
use tool_core::insertion::{InsertOutcome, NotSent, TextOutput, WindowId};
use tool_fixtures::Case;
use tool_linux::{ActiveWindow, ClipboardPaste, DisplayServer, SystemClipboard};
use tool_os::command::OutputMode;

use crate::replay::support::{
    Call, LONG, Log, Recorder, ScriptedTools, fails, list, load, prints, programs, recorded_answer,
    recorded_calls, replay, stuck_tools, text, texts,
};

const BROWSER: &str = r#"{"address": "0x55d0c1f0", "class": "firefox"}"#;
const BROWSER_ID: WindowId = WindowId(0x55d0_c1f0);

struct Setup {
    tools: Arc<ScriptedTools>,
    clipboard: Arc<SystemClipboard>,
    log: Arc<Log>,
    output: ClipboardPaste,
}

fn start(tools: Arc<ScriptedTools>) -> Setup {
    let clipboard = Arc::new(SystemClipboard::with_commands(tools.clone(), DisplayServer::Wayland));
    let log = Arc::new(Log::default());
    let output = ClipboardPaste::start(tools.clone(), clipboard.clone(), log.clone()).expect("a thread");
    Setup { tools, clipboard, log, output }
}

/// The recorded cases begin when the text has already been copied.
fn with_clipboard(input: &Value) -> Arc<ScriptedTools> {
    let installed = [texts(&input["tools"]), vec!["wl-copy"]].concat();
    let answers = input["results"].clone();
    ScriptedTools::new(&installed, move |call| recorded_answer(&answers[call.program()]))
}

fn warnings(lines: &[&str]) -> Vec<(Severity, String)> {
    lines.iter().map(|line| (Severity::Warning, line.to_string())).collect()
}

const PASTE_IT_YOURSELF: &str = "send_paste_keystroke: neither wtype nor ydotool is available; \
                                 text was copied to clipboard, paste manually with Ctrl+V.";

const CHANGED_KEYS: &[(usize, &str)] = &[
    (9, "the next tool is tried when `wtype` ends with an error"),
    (11, "an error of `ydotool` is a failure"),
];

#[test]
fn the_window_decides_which_keys_are_pressed() {
    replay("send_paste_keystroke", CHANGED_KEYS, |Case { index, input, output }| {
        let setup = start(with_clipboard(&input));
        let outcome = setup.output.insert("hello", None);
        let mut calls = setup.tools.calls.all();
        assert_eq!(calls.remove(0).program(), "wl-copy", "case {index}");
        // What the tools print is read now, for the log.
        let captured = |call| Call { output: OutputMode::Capture, ..call };
        let expected: Vec<_> = recorded_calls(&output["calls"]).into_iter().map(captured).collect();
        assert_eq!(calls, expected, "case {index}");
        // The reason of a failure has other words, but follows the same beginning.
        let beginning = |line: &str| line.split(": ").next().unwrap_or_default().to_owned();
        let lines: Vec<_> = setup.log.all().iter().map(|(_, line)| beginning(line)).collect();
        let recorded = list(&output["log"]).iter().map(|entry| beginning(text(&entry["message"])));
        assert_eq!(lines, recorded.collect::<Vec<_>>(), "case {index}");
        let only_copied = lines.iter().any(|line| line == "send_paste_keystroke");
        assert_eq!(outcome == InsertOutcome::Sent, !only_copied, "case {index}: {outcome:?}");
    });
}

#[test]
fn the_next_tool_presses_the_keys_when_one_fails() {
    let case = &load("send_paste_keystroke")[9];
    let setup = start(with_clipboard(&case.input));
    assert_eq!(setup.output.insert("hello", None), InsertOutcome::Sent);
    assert_eq!(programs(&setup.tools.calls.all()), ["wl-copy", "wtype", "ydotool"]);
    assert_eq!(setup.log.all(), warnings(&["wtype failed: exit code 1"]));
}

#[test]
fn a_text_without_keys_is_only_copied() {
    let case = &load("send_paste_keystroke")[11];
    let setup = start(with_clipboard(&case.input));
    let failures = ["wtype failed: the program did not finish in time", "ydotool failed: exit code 2"];
    let not_sent = NotSent::ToolFailed(failures.join("; "));
    assert_eq!(setup.output.insert("hello", None), InsertOutcome::CopiedOnly(not_sent));
    assert_eq!(setup.log.all(), warnings(&[failures[0], failures[1], PASTE_IT_YOURSELF]));

    let setup = start(ScriptedTools::new(&["wl-copy"], |_| prints("")));
    let not_sent = NotSent::ToolFailed("neither wtype nor ydotool is installed".to_owned());
    assert_eq!(setup.output.insert("hello", None), InsertOutcome::CopiedOnly(not_sent));
    assert_eq!(setup.log.all(), warnings(&[PASTE_IT_YOURSELF]));
}

#[test]
fn the_steps_have_the_recorded_order() {
    let program = |step: &str| match step {
        "copy" => Some("wl-copy"),
        "keystroke" => Some("wtype"),
        _ => None,
    };
    for Case { index, input, output } in load("paste_now_linux") {
        let failing = input["failing_step"].as_str().and_then(program);
        let tools = ScriptedTools::new(&["wl-copy", "wtype"], move |call| {
            if failing == Some(call.program()) { fails("") } else { prints("") }
        });
        let setup = start(tools);
        let outcome = setup.output.insert(text(&input["text"]), None);
        assert_eq!(outcome == InsertOutcome::Sent, output["returned"] == true, "case {index}: {outcome:?}");
        let steps = list(&output["trace"]).iter().filter_map(|step| program(text(&step[0])));
        assert_eq!(programs(&setup.tools.calls.all()), steps.collect::<Vec<_>>(), "case {index}");
    }
}

#[test]
fn a_text_that_was_not_copied_is_reported() {
    let setup = start(ScriptedTools::new(&["wl-copy", "wtype"], |_| fails("")));
    let reason = "wl-copy failed: exit code 1";
    assert_eq!(setup.output.insert("hello", None), InsertOutcome::Failed(reason.to_owned()));
    let line = format!("PASTE_ERROR  | platform paste failed: {reason}");
    assert_eq!(setup.log.all(), [(Severity::Error, line)]);
    let nothing = InsertOutcome::Failed("there is no text to insert".to_owned());
    assert_eq!(setup.output.insert("", None), nothing);
}

#[test]
fn the_other_programs_get_time_for_the_text() {
    let moments = Arc::new(Recorder::default());
    let tools = ScriptedTools::new(&["wl-copy", "wtype"], {
        let moments = Arc::clone(&moments);
        move |_| {
            moments.push(Instant::now());
            prints("")
        }
    });
    assert_eq!(start(tools).output.insert("hello", None), InsertOutcome::Sent);
    let moments = moments.all();
    assert!(moments[1] - moments[0] >= Duration::from_millis(20));
    assert!(moments[1].elapsed() >= Duration::from_millis(50));
}

#[test]
fn the_window_in_use_is_remembered() {
    let setup = start(ScriptedTools::new(&["hyprctl"], |_| prints(BROWSER)));
    assert_eq!(setup.output.capture_target(), Some(BROWSER_ID));
    let setup = start(ScriptedTools::new(&[], |_| prints("")));
    assert_eq!(setup.output.capture_target(), None);
}

#[test]
fn another_window_does_not_get_the_text() {
    let other_window = r#"{"address": "0x55d0c1f1", "class": "firefox"}"#;
    let target_lost = InsertOutcome::CopiedOnly(NotSent::TargetLost);
    for (window, expected) in
        [(BROWSER, InsertOutcome::Sent), (other_window, target_lost.clone()), ("{}", target_lost)]
    {
        let tools = ScriptedTools::new(&["wl-copy", "hyprctl", "wtype"], move |_| prints(window));
        let setup = start(tools);
        assert_eq!(setup.output.insert("hello", Some(BROWSER_ID)), expected, "{window}");
        let sent = expected == InsertOutcome::Sent;
        let calls = setup.tools.calls.all();
        assert_eq!(programs(&calls).contains(&"wtype"), sent, "{window}");
        let line = "PASTE_WARN   | original target unavailable; text copied";
        let lines = if sent { vec![] } else { vec![line] };
        assert_eq!(setup.log.all(), warnings(&lines), "{window}");
    }
}

/// Otherwise a screenshot could be pasted instead of the text.
#[test]
fn another_copy_waits_until_the_text_has_been_pasted() {
    let (begin, may_begin) = mpsc::channel();
    let (copied, other_copy) = mpsc::channel();
    let other_copy = Mutex::new(other_copy);
    let tools = ScriptedTools::new(&["wl-copy", "wtype"], move |call| {
        if call.program() == "wtype" {
            begin.send(()).unwrap();
            // Time enough for a copy that does not wait.
            let result = other_copy.lock().unwrap().recv_timeout(Duration::from_millis(100));
            assert_eq!(result, Err(mpsc::RecvTimeoutError::Timeout));
        }
        prints("")
    });
    let setup = start(tools);
    let clipboard = Arc::clone(&setup.clipboard);
    let other = thread::spawn(move || {
        may_begin.recv_timeout(LONG).unwrap();
        clipboard.set_text("a link").unwrap();
        // Nobody waits for it when everything goes well.
        let _ = copied.send(());
    });
    assert_eq!(setup.output.insert("hello", None), InsertOutcome::Sent);
    other.join().unwrap();
    assert_eq!(programs(&setup.tools.calls.all()), ["wl-copy", "wtype", "wl-copy"]);
}

#[test]
fn no_text_is_accepted_after_the_stop() {
    let setup = start(ScriptedTools::new(&["wl-copy", "wtype"], |_| prints("")));
    setup.output.stop();
    let interrupted = InsertOutcome::Failed("the insertion was interrupted".to_owned());
    assert_eq!(setup.output.insert("hello", None), interrupted);
    assert_eq!(setup.tools.calls.all(), []);
}

#[test]
fn the_stop_prevents_the_keys_of_an_insertion_that_has_begun() {
    let (tools, release) = stuck_tools(&["wl-copy", "wtype"]);
    let setup = start(tools);
    thread::scope(|scope| {
        let insertion = scope.spawn(|| setup.output.insert("hello", None));
        setup.tools.calls.wait_for(1);
        // It does not wait forever for the copy, which cannot end yet.
        setup.output.stop();
        drop(release);
        let not_sent = NotSent::ToolFailed("the program is ending".to_owned());
        assert_eq!(insertion.join().unwrap(), InsertOutcome::CopiedOnly(not_sent));
    });
    assert_eq!(programs(&setup.tools.calls.all()), ["wl-copy"]);
    assert_eq!(setup.log.all(), warnings(&["PASTE_WARN   | program is ending; text copied"]));
}

#[test]
fn the_class_of_the_window_is_read_as_recorded() {
    const CHANGED: &[(usize, &str)] = &[(12, "a class is always a text")];
    replay("focused_window_class", CHANGED, |Case { index, input, output }| {
        let tools = ScriptedTools::recorded(&input);
        assert_eq!(ActiveWindow::query(&*tools).class, text(&output["returned"]), "case {index}");
        assert_eq!(tools.calls.all(), recorded_calls(&output["calls"]), "case {index}");
    });
}

#[test]
fn terminals_are_recognized() {
    /// These differ from a known name only in the case of the letters, or are variants of it.
    const NOW_KNOWN: [&str; 6] = ["Kitty", "XTerm", "footclient", "st-256color", "Gnome-terminal", "Tilix"];
    for Case { index, input, output } in load("terminal_window_classes") {
        let class = text(&input);
        let window = ActiveWindow { id: None, class: class.to_owned() };
        let expected = output == true || NOW_KNOWN.contains(&class);
        assert_eq!(window.is_terminal(), expected, "case {index}: {class}");
    }
}
