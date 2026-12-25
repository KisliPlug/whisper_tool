//! Copying through `wl-copy`, `xclip` and `xsel`.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::{fs, io};

use serde_json::{Value, json};
use tool_core::clipboard::Clipboard;
use tool_fixtures::Case;
use tool_linux::{DisplayServer, SystemClipboard};
use tool_os::command::CommandError;

use crate::replay::support::{
    Call, ScriptedTools, fails, from_base64, load, prints, programs, recorded_calls, replay, text,
};

/// Copies something with the tools of a recorded case. Returns the error and the calls.
fn copy(
    input: &Value,
    action: impl FnOnce(&SystemClipboard) -> io::Result<()>,
) -> (Option<String>, Vec<Call>) {
    let tools = ScriptedTools::recorded(input);
    let wayland_display = input["env"]["WAYLAND_DISPLAY"].as_str().map(OsStr::new);
    let display = DisplayServer::from_wayland_display(wayland_display);
    let error = action(&SystemClipboard::with_commands(tools.clone(), display)).err();
    (error.map(|error| error.to_string()), tools.calls.all())
}

fn copy_text(input: &Value) -> (Option<String>, Vec<Call>) {
    copy(input, |clipboard| clipboard.set_text(text(&input["text"])))
}

fn copy_picture(input: &Value) -> (Option<String>, Vec<Call>) {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("picture.png");
    fs::write(&path, from_base64(&input["file_base64"])).expect("a new file");
    copy(input, |clipboard| clipboard.set_files(&[path]))
}

const NO_TOOL: &str = "there is no other way to copy than through a tool, so this is an error now";
const NEXT_TOOL: &str = "the next tool is tried when one fails";
const CHANGED_TEXTS: &[(usize, &str)] = &[
    (0, NO_TOOL),
    (8, NO_TOOL),
    (9, NO_TOOL),
    (16, NO_TOOL),
    (17, NO_TOOL),
    (34, NEXT_TOOL),
    (35, NEXT_TOOL),
    (36, NEXT_TOOL),
    (37, NEXT_TOOL),
    (38, NEXT_TOOL),
    (39, NEXT_TOOL),
    (40, "the exit code of the tool counts"),
    (43, NO_TOOL),
];

#[test]
fn texts_are_copied_with_the_recorded_calls() {
    replay("clipboard_copy", CHANGED_TEXTS, |Case { index, input, output }| {
        let (error, calls) = copy_text(&input);
        assert_eq!(calls, recorded_calls(&output["calls"]), "case {index}");
        assert_eq!(error.is_some(), output["error"].is_object(), "case {index}: {error:?}");
    });
}

#[test]
fn pictures_are_copied_with_the_recorded_calls() {
    for Case { index, input, output } in load("clipboard_copy_image") {
        let (error, calls) = copy_picture(&input);
        assert_eq!(calls, recorded_calls(&output["calls"]), "case {index}");
        assert_eq!(error.is_some(), output["error"].is_object(), "case {index}: {error:?}");
    }
}

#[test]
fn without_a_tool_the_user_learns_what_to_install() {
    const NO_TEXT_TOOL: &str = "no clipboard backend: install wl-copy (Wayland) or xclip or xsel (X11)";
    const NO_PICTURE_TOOL: &str = "no image-clipboard backend: install wl-copy (Wayland) or xclip (X11)";
    let wayland =
        json!({"env": {"WAYLAND_DISPLAY": "wayland-1"}, "tools": [], "text": "", "file_base64": ""});
    // This tool does not work here.
    let x11 = json!({"env": {}, "tools": ["wl-copy"], "text": "", "file_base64": ""});
    for input in [wayland, x11] {
        assert_eq!(copy_text(&input), (Some(NO_TEXT_TOOL.to_owned()), vec![]));
        assert_eq!(copy_picture(&input), (Some(NO_PICTURE_TOOL.to_owned()), vec![]));
    }
}

#[test]
fn the_next_tool_is_tried_when_one_fails() {
    let cases = load("clipboard_copy");
    for case in &cases[34..=39] {
        let (error, calls) = copy_text(&case.input);
        assert_eq!(error, None, "case {}", case.index);
        assert_eq!(programs(&calls), [text(&case.input["tools"][0]), "xsel"], "case {}", case.index);
        assert_eq!(calls[1].stdin.as_deref(), Some(&b"hello"[..]), "case {}", case.index);
    }
}

#[test]
fn the_error_names_every_tool_that_has_failed() {
    let tools = ScriptedTools::new(&["wl-copy", "xclip"], |call| match call.program() {
        "wl-copy" => fails("this message is not read"),
        _ => Err(CommandError::TimedOut),
    });
    let clipboard = SystemClipboard::with_commands(tools, DisplayServer::Wayland);
    let expected = "wl-copy failed: exit code 1; xclip failed: the program did not finish in time";
    assert_eq!(clipboard.set_text("hello").unwrap_err().to_string(), expected);
}

#[test]
fn only_the_first_file_is_copied() {
    let folder = tempfile::tempdir().unwrap();
    let files = ["first.png", "second.png"].map(|name| folder.path().join(name));
    for file in &files {
        fs::write(file, file.file_name().unwrap().as_encoded_bytes()).unwrap();
    }
    let tools = ScriptedTools::new(&["wl-copy"], |_| prints(""));
    SystemClipboard::with_commands(tools.clone(), DisplayServer::Wayland).set_files(&files).unwrap();
    let calls = tools.calls.all();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].stdin.as_deref(), Some(&b"first.png"[..]));
}

#[test]
fn a_file_that_cannot_be_read_is_named() {
    let tools = ScriptedTools::new(&["wl-copy"], |_| fails("not reached"));
    let clipboard = SystemClipboard::with_commands(tools.clone(), DisplayServer::Wayland);
    let missing = PathBuf::from("no such folder").join("picture.png");
    let error = clipboard.set_files(std::slice::from_ref(&missing)).unwrap_err().to_string();
    assert!(error.starts_with(&format!("{}: ", missing.display())), "{error}");
    assert_eq!(clipboard.set_files(&[]).unwrap_err().to_string(), "there is no file to copy");
    assert_eq!(tools.calls.all(), []);
}
