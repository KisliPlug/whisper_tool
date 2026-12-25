//! Replays recorded sequences of keys, and compares everything that can be seen from outside.

use std::fs;
use std::io;

use serde_json::{Value, json};
use tool_core::screen::{
    Delivery, EditorOutcome, ExportsAtExit, NotePicture, Rect, ScreenCommand, ScreenControl, ScreenError,
    Screenshot,
};
use tool_fixtures::document;
use tool_screen::ScreenService;
use tool_screen::shot::ClipboardFiles;

use crate::service::stage::{Answer, REGION, Script, Stage, normalized, picture, screenshot};

const NO_SPACE: &str = "[Errno 28] No space left on device";

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn recorded_cases(name: &str) -> Vec<Value> {
    list(&document(env!("CARGO_MANIFEST_DIR"), name)["cases"]).to_vec()
}

/// What one case leads to.
#[derive(Clone, Debug, PartialEq)]
struct Outcome {
    /// What the fakes note, for every event.
    parts: Vec<Vec<Value>>,
    files: Value,
    folders: Value,
}

/// Fakes cannot see what happens inside of the service or behind a port.
fn is_visible(entry: &Value) -> bool {
    match text(&entry[0]) {
        "event" | "state" | "thread" | "capture_screen" | "root.destroy" => false,
        "select_region" => entry[1] == "live",
        "log" => !text(&entry[2]).starts_with("SHOT_FROZEN"),
        _ => true,
    }
}

/// Errors stand at the end of the line itself, and not in a stack trace below it.
fn with_error(entry: &Value) -> Value {
    let Some((_, error)) = entry[3].as_str().and_then(|trace| trace.rsplit_once(": ")) else {
        return entry.clone();
    };
    let line = text(&entry[2]);
    let line = if line.ends_with(error) { line.to_owned() } else { format!("{line}: {error}") };
    json!(["log", entry[1], line])
}

/// The end of a recording has another order. The sound and the border are not in the way of the last frame,
/// and the path is copied before the export, because that can take minutes.
fn rank_at_the_end_of_a_recording(entry: &Value) -> usize {
    const ORDER: [&str; 5] = ["recorder.stop", "sound", "border.hide", "clipboard_copy", "export_all"];
    ORDER.iter().position(|name| entry[0] == *name).unwrap_or(ORDER.len())
}

/// The recorded outcome with the differences that all cases have.
fn recorded_outcome(case: &Value) -> Outcome {
    let output = &case["output"];
    let mut parts: Vec<Vec<Value>> = list(&output["trace"])
        .split(|entry| entry[0] == "event")
        // Nothing happens before the first event.
        .skip(1)
        .map(|part| part.iter().filter(|entry| is_visible(entry)).map(with_error).collect())
        .collect();
    for part in &mut parts {
        if part.iter().any(|entry| entry[0] == "recorder.stop") {
            part.sort_by_key(rank_at_the_end_of_a_recording);
        }
        for entry in part {
            *entry = normalized(entry.take(), "<OUT>");
        }
    }
    Outcome { parts, files: output["files"].clone(), folders: output["folders"].clone() }
}

/// Lets a fake look into the recorded case.
fn answer<T: 'static>(case: &Value, look: fn(&Value) -> Result<T, ScreenError>) -> Answer<T> {
    let case = case.clone();
    Box::new(move || look(&case))
}

fn recorded_error(case: &Value, port: &str) -> Result<(), ScreenError> {
    match case["input"]["script"]["errors"][port].as_str() {
        Some(error) => Err(ScreenError::new(error)),
        None => Ok(()),
    }
}

fn recorded_region(case: &Value) -> Option<Rect> {
    let Some(regions) = case["input"]["script"]["regions"].as_array() else {
        return Some(REGION);
    };
    let sides: Vec<i32> = serde_json::from_value(regions[0].clone()).ok()?;
    Some(Rect { x: sides[0], y: sides[1], width: sides[2] as u32, height: sides[3] as u32 })
}

/// The part of a region that was on the recorded desktop. It ended at x = -520.
fn visible_part(region: Rect) -> Rect {
    const RIGHT: i32 = -520;
    Rect { width: region.width.min((RIGHT - region.x).max(0) as u32), ..region }
}

fn take(case: &Value) -> Result<Option<Screenshot>, ScreenError> {
    recorded_error(case, "capture_screen")?;
    recorded_error(case, "select_region")?;
    // On Wayland other programs take the picture. What they did is only in the name of the case.
    match text(&case["name"]) {
        "Wayland cancelled" => Ok(None),
        "Wayland grim fails" => Err(ScreenError::new("grim failed for region '1,2 3x4': no output")),
        name if name.starts_with("Wayland") => Ok(Some(screenshot(Rect { x: 0, y: 0, width: 4, height: 3 }))),
        _ => Ok(recorded_region(case).map(|region| screenshot(visible_part(region)))),
    }
}

fn edit(case: &Value) -> Result<EditorOutcome, ScreenError> {
    recorded_error(case, "annotator")?;
    let annotation = &case["input"]["script"]["annotation"];
    if annotation.is_null() {
        return Ok(EditorOutcome::Discarded);
    }
    if annotation["png_only"] == false {
        let annotations = annotation["metadata"].to_string().into_bytes();
        return Ok(EditorOutcome::Project { image: picture(4, 3), annotations });
    }
    let note = |note: &Value| NotePicture {
        image: picture(4, 3),
        note_name: note["note_name"].as_str().map(str::to_owned),
    };
    let copies_files = annotation["clipboard_image"] == true;
    Ok(EditorOutcome::Pictures {
        notes: list(&annotation["images"]).iter().map(note).collect(),
        delivery: if copies_files { Delivery::Files } else { Delivery::PathOfFirst },
    })
}

/// Lets the fakes do what the original surroundings have done.
fn recorded_script(case: &Value) -> Script {
    let script = &case["input"]["script"];
    let fails = |port: &'static str| {
        let case = case.clone();
        move || recorded_error(&case, port)
    };
    let as_io_error = |error: ScreenError| io::Error::other(error.to_string());
    let (export, save, copy) = (fails("export_all"), fails("save_png"), fails("clipboard"));
    Script {
        take: answer(case, take),
        pick: answer(case, |case| recorded_error(case, "select_region").map(|()| recorded_region(case))),
        show_border: answer(case, |case| recorded_error(case, "border.show")),
        finish_recording: answer(case, |case| {
            recorded_error(case, "recorder.stop")?;
            let count = case["input"]["script"]["frames"].as_u64().unwrap_or(30);
            Ok((count as usize, None))
        }),
        export: Box::new(move |_| export()),
        open_editor: answer(case, |case| recorded_error(case, "launch")),
        edit: answer(case, edit),
        save_picture: Box::new(move |_| save().map_err(as_io_error)),
        copy: Box::new(move || copy().map_err(as_io_error)),
        clipboard_files: if script["platform"] == "linux" {
            ClipboardFiles::FirstAsPicture
        } else {
            ClipboardFiles::All
        },
        frame_rate: script["fps"].as_f64().unwrap_or(15.0),
        ..Script::default()
    }
}

fn send(service: &ScreenService, event: &str) {
    match event {
        "video" => service.send(ScreenCommand::ToggleVideo),
        "shot_plain" => service.send(ScreenCommand::TakeScreenshot),
        "shot_edit" => service.send(ScreenCommand::EditScreenshot),
        "__shutdown__" => service.stop(ExportsAtExit::Finish),
        // There is no way to send anything else.
        _ => {}
    }
}

/// The recorded traces do not have the lines about pressed keys. Whether a popup says that the program waits
/// for an export depends on how fast that is.
fn comparable(entries: &[Value]) -> Vec<Value> {
    let is_key = |entry: &Value| entry[2].as_str().is_some_and(|line| line.starts_with("KEY"));
    let is_waiting = |entry: &Value| entry[1]["title"] == "Saving Recording";
    entries.iter().filter(|entry| !is_key(entry) && !is_waiting(entry)).cloned().collect()
}

/// Runs a case and compares it with what is expected. Waits for the end of each part before the next event.
fn check(name: &str, case: &Value, expected: &Outcome) {
    let stage = Stage::new(recorded_script(case));
    for folder in list(&case["input"]["existing_folders"]) {
        fs::create_dir_all(stage.output().join(text(folder))).expect("a writable folder");
    }
    let service = stage.start();
    let mut count = 0;
    for (event, part) in list(&case["input"]["events"]).iter().zip(&expected.parts) {
        send(&service, text(event));
        count += part.len();
        stage.wait_until(|entries| comparable(entries).len() >= count);
    }
    service.stop(ExportsAtExit::Finish);
    assert_eq!(json!(comparable(&stage.entries())), json!(expected.parts.concat()), "{name}");
    let (files, folders) = stage.saved();
    assert_eq!((json!(files), json!(folders)), (expected.files.clone(), expected.folders.clone()), "{name}");
}

/// Replays all cases of a file. `change` turns the outcome of a case in `changed` into the one of today.
fn replay(file: &str, changed: &[(usize, &str)], change: impl Fn(usize, &mut Outcome)) {
    for (index, case) in recorded_cases(file).iter().enumerate() {
        // There is only one editor, so there is nothing to fall back to.
        if case["input"]["script"]["tk_fallback"] == true {
            continue;
        }
        let name = format!("{file} {index}: {}", text(&case["name"]));
        let recorded = recorded_outcome(case);
        let mut expected = recorded.clone();
        change(index, &mut expected);
        let is_listed = changed.iter().any(|(changed, _)| *changed == index);
        assert_eq!(expected != recorded, is_listed, "{name}");
        check(&name, case, &expected);
    }
}

fn recording_failed(message: &str) -> Value {
    let popup = json!({
        "title": "Recording Failed",
        "message": message,
        "ok": false,
        "subject_label": "Action",
        "subject": "screen-record",
        "detail": null,
    });
    json!(["toast", popup])
}

const EVERY_FILE: &str = "every file that is missing has its own line in the log";
const POPUP: &str = "a failure has a popup, because nobody reads the log all the time";
const CHANGED_RECORDINGS: &[(usize, &str)] = &[
    (5, EVERY_FILE),
    (6, EVERY_FILE),
    (10, "the end of the program always saves a running recording"),
    (11, POPUP),
    (12, POPUP),
    (13, POPUP),
    (15, "a recording never gets into the folder of another one"),
];

fn change_recording(index: usize, outcome: &mut Outcome) {
    match index {
        5 | 6 => {
            let end = &mut outcome.parts[1];
            let line = end.iter().position(|entry| entry[0] == "log").expect("a line about the failure");
            let failure = |file: &str| {
                json!(["log", "ERROR", format!("VIDEO_ERROR  | export failed: {file}: {NO_SPACE}")])
            };
            end.splice(line..=line, ["recording.gif", "recording.mp4", "frames.png"].map(failure));
        }
        10 => *outcome = recorded_outcome(&recorded_cases("controller_video")[7]),
        11 => {
            for part in &mut outcome.parts {
                part.push(recording_failed("Could not start recording: boom"));
            }
        }
        12 => {
            let start = &mut outcome.parts[0];
            // There is no border that could be hidden, but there is a recording that has to end.
            start.retain(|entry| entry[0] != "border.hide");
            start.insert(start.len() - 1, json!(["recorder.discard"]));
            start.push(recording_failed("Could not start recording: boom"));
        }
        13 => outcome.parts[1].push(recording_failed("Could not finish recording: boom")),
        15 => {
            let end = json!(outcome.parts[1]).to_string().replace("20260304_050607", "20260304_050607_2");
            outcome.parts[1] = serde_json::from_str(&end).expect("the same structure");
            outcome.folders = json!(["20260304_050607", "20260304_050607_2"]);
        }
        _ => {}
    }
}

#[test]
fn recordings_leave_the_recorded_traces() {
    replay("controller_video", CHANGED_RECORDINGS, change_recording);
}

const CHANGED_SCREENSHOTS: &[(usize, &str)] = &[
    (4, "the port takes the picture and lets the user mark the region, so both fail in the same way"),
    (7, "a folder without a picture is removed"),
];

fn change_screenshot(index: usize, outcome: &mut Outcome) {
    match index {
        4 => *outcome = recorded_outcome(&recorded_cases("controller_screenshot")[3]),
        7 => outcome.folders = json!([]),
        _ => {}
    }
}

#[test]
fn screenshots_leave_the_recorded_traces() {
    replay("controller_screenshot", CHANGED_SCREENSHOTS, change_screenshot);
}

const RESCUED: &str = "a picture is saved without notes when the editor fails";
const CHANGED_ANNOTATIONS: &[(usize, &str)] = &[(9, RESCUED), (10, RESCUED)];

fn change_annotation(index: usize, outcome: &mut Outcome) {
    const PICTURE: &str = r"<OUT>\screenshot_20260304_050607\screenshot.png";
    if !matches!(index, 9 | 10) {
        return;
    }
    let part = &mut outcome.parts[0];
    let popup = part.pop().expect("a popup about the failure");
    let line =
        format!("SHOT_SAVED   | mode=edit region=641x481 files=1 encode=# ms clip=# ms primary={PICTURE}");
    let popup = json!({
        "title": "Screenshot Saved, Annotator Failed",
        "message": popup[1]["message"],
        "ok": false,
        "subject_label": "File",
        "subject": PICTURE,
        "detail": "The image was saved without annotations. File path copied to clipboard.",
    });
    part.extend([
        json!(["save_png", [481, 641, 3], PICTURE]),
        json!(["sound", "shutter"]),
        json!(["clipboard_copy", PICTURE]),
        json!(["log", "INFO", line]),
        json!(["toast", popup]),
    ]);
    outcome.files = json!(["screenshot_20260304_050607/screenshot.png"]);
    outcome.folders = json!(["screenshot_20260304_050607"]);
}

#[test]
fn edited_screenshots_leave_the_recorded_traces() {
    replay("controller_annotation", CHANGED_ANNOTATIONS, change_annotation);
}

#[test]
fn screenshots_on_wayland_leave_the_recorded_traces() {
    replay("controller_wayland", &[], |_, _| {});
}
