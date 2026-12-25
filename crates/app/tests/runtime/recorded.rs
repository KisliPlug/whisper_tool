//! What a recorded case expects, in the words of the trace.

use serde_json::{Value, json};
use tool_core::notification::Notification;
use tool_fixtures::Case;

use crate::runtime::trace::popup_line;
use crate::runtime::world::FIRST_WINDOW;

/// Events that always have the same line.
const FIXED_LINES: [(&str, &str); 11] = [
    ("capture_target_window", "output capture target"),
    ("focus_ensure_locked", "focus enable"),
    ("focus_restore_if_locked", "focus restore"),
    ("focus_toggle", "focus toggle"),
    ("hotkeys_start", "keys start"),
    ("indicator_hide", "indicator off"),
    ("monitor_start", "monitor start"),
    ("recorder_start", "audio start"),
    ("recorder_stop", "audio stop"),
    ("recorder_warmup", "audio warm up"),
    ("screen_start", "screen start"),
];

/// Events without a line: how the recorded program was built, and in which order its services ended.
const SILENT_EVENTS: [&str; 23] = [
    "hotkeys_new",
    "hotkeys_set_tick",
    "hotkeys_stop",
    "hotkeys_wait",
    "hotkeys_wait_returned",
    "inserter_new",
    "inserter_poll",
    "inserter_shutdown",
    "log_open",
    "monitor_new",
    "monitor_stop",
    "notifier_new",
    "notifier_start",
    "notifier_stop",
    "recorder_close",
    "screen_new",
    "screen_stop",
    "state",
    "step",
    "thread_join",
    "thread_start",
    "transcriber_new",
    "warm_up",
];

/// Texts that are different on purpose: the advice is outdated, an error has no type any more, and the console
/// calls the focus lock by the title of the popup.
const NEW_WORDS: [(&str, &str); 9] = [
    (" Install nvidia-cublas-cu12 and nvidia-cudnn-cu12 for GPU speed.", ""),
    ("exception: RuntimeError: ", "exception: "),
    ("exception: ValueError: ", "exception: "),
    ("🔒 Focus lock ON (was 200000ms → now 600000ms)", "Focus Lock Enabled"),
    ("🔓 Focus lock OFF (restored 200000ms)", "Focus Lock Disabled"),
    ("Focus lock auto-enabled.", "Focus Lock Enabled"),
    ("Focus lock already active.", "Focus Lock Enabled"),
    ("Focus-lock toggle failed (see activity.log)", "Focus Lock Failed"),
    ("Focus-lock auto-enable failed (see activity.log)", "Focus Lock Failed"),
];

pub(crate) fn lines(case: &Case) -> Vec<String> {
    let renew = |line: String| NEW_WORDS.iter().fold(line, |line, (old, new)| line.replace(old, new));
    events(case).iter().filter_map(line).map(renew).collect()
}

fn events(case: &Case) -> &[Value] {
    case.output["events"].as_array().expect("a list of events")
}

/// `None` for an event that leaves nothing in the trace.
fn line(event: &Value) -> Option<String> {
    let text = |key: &str| event[key].as_str().unwrap_or_default();
    let kind = text("event");
    if let Some((_, line)) = FIXED_LINES.iter().find(|(other, _)| *other == kind) {
        return Some((*line).to_owned());
    }
    if SILENT_EVENTS.contains(&kind) {
        return None;
    }
    Some(match kind {
        "beep" => format!("cue {}", cue(text("kind"))),
        "command_result" => popup_line(&command_popup(event)),
        "hotkey_bind" => format!("keys bind {} {}", text("hotkey"), text("mode")),
        "indicator_show" => format!("indicator {} {}", text("mode"), text("device")),
        "kill_processes_matching" => format!("kill {}", text("target")),
        "load_model" => format!("engine load {}", text("device")),
        "log" => format!("log {} {}", text("level").to_lowercase(), log_text(event)),
        "notify" => popup_line(&popup(event)),
        "paste_now" => format!("output insert {:?} into window {FIRST_WINDOW}", text("text")),
        "print" => return printed_line(event),
        "recorder_new" if event["recorder"] == 1 => format!("audio new {}", microphone(event)),
        // Replaces one that hangs. That is the business of the audio service.
        "recorder_new" => return None,
        "recorder_set_device" => format!("audio use {}", microphone(event)),
        "sentinel_state" if event["exists"] == true => "stop file is there".to_owned(),
        "sentinel_state" => "stop file is gone".to_owned(),
        "transcribe" => {
            let language = event["language"].as_str().unwrap_or("configured");
            format!("engine transcribe {} samples, {language}", event["samples"])
        }
        _ => panic!("unknown event: {event}"),
    })
}

fn cue(kind: &str) -> &'static str {
    match kind {
        "start" => "VoiceStart",
        "stop" => "VoiceStop",
        "error" => "VoiceError",
        _ => panic!("unknown sound: {kind}"),
    }
}

fn microphone(event: &Value) -> &str {
    event["device"].as_str().unwrap_or("system default")
}

/// The reason of an error was only recorded as a part of the traceback. Now it belongs to the line.
fn log_text(event: &Value) -> String {
    let message = event["message"].as_str().expect("the text of the log line");
    match event["traceback_of"].as_str().and_then(|error| error.split_once(": ")) {
        Some((_, reason)) if !message.contains(reason) => format!("{message}: {reason}"),
        _ => message.to_owned(),
    }
}

/// `None` for everything around the messages: empty lines, frames and most of the overview of the start.
fn printed_line(event: &Value) -> Option<String> {
    let text = event["text"].as_str()?.trim_start();
    let Some((_, message)) = text.strip_prefix('[').and_then(|text| text.split_once("] ")) else {
        // The overview has tests of its own. What counts here is the device that it names.
        let (_, device) = text.strip_prefix("Device ")?.split_once(": ")?;
        return Some(format!("banner {}", device.trim_start_matches("✓ ").to_lowercase()));
    };
    Some(format!("print {} {message}", color(event["ansi"].as_str().unwrap_or_default())))
}

/// The first color of a line. White does not count, because the time of day is white in most lines.
fn color(line: &str) -> &'static str {
    let name = |part: &str| match part.split_once('m')?.0 {
        "31" => Some("red"),
        "32" => Some("green"),
        "33" => Some("yellow"),
        "35" => Some("magenta"),
        "36" => Some("cyan"),
        _ => None,
    };
    line.split("\u{1b}[").find_map(name).unwrap_or("white")
}

pub(crate) fn popup(event: &Value) -> Notification {
    let text = |key: &str| event[key].as_str().map(str::to_owned);
    Notification {
        title: text("title").expect("a title"),
        message: text("message").expect("a message"),
        succeeded: event["ok"] == true,
        subject_label: text("subject_label"),
        subject: text("subject"),
        detail: text("detail"),
        lifetime: None,
    }
}

/// The recorded program left the wording of this popup to another function.
fn command_popup(event: &Value) -> Notification {
    let text = |key: &str| event[key].as_str();
    let message = text("message").expect("a message");
    let popup = if event["ok"] == true {
        Notification::success("Command Completed", message)
    } else {
        Notification::failure("Command Failed", message)
    };
    popup
        .with_subject("Command", text("command_id").unwrap_or("unrecognized-command"))
        .with_detail(format!("Heard: {}", text("spoken_text").expect("the spoken text")))
}

/// How the services behaved in a case.
///
/// The focus lock writes its own reports now. So the fake reports what was recorded after the same call.
pub(crate) fn behaviour(case: &Case) -> Value {
    let mut behaviour = case.input["behaviour"].clone();
    let events = events(case);
    for (index, event) in events.iter().enumerate() {
        let function = match event["event"].as_str() {
            Some(name @ ("focus_ensure_locked" | "focus_toggle")) => name,
            Some("focus_restore_if_locked") => "focus_restore",
            _ => continue,
        };
        let next = |kind: &str| events[index..].iter().find(|event| event["event"] == kind);
        let log = next("log").expect("every change of the focus lock is logged");
        behaviour[function] =
            json!({ "level": log["level"], "line": log_text(log), "popup": next("notify") });
    }
    behaviour
}
