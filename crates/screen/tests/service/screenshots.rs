use std::fs;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::cue::{Cue, CuePlayer};
use tool_core::mutex::lock;
use tool_core::screen::{
    Delivery, EditorOutcome, ExportsAtExit, NotePicture, Rect, ScreenActivity, ScreenCommand, ScreenControl,
    ScreenError, Screenshot,
};
use tool_fixtures::{Case, load};
use tool_screen::{ScreenPorts, ScreenService};

use crate::service::stage::{Gate, REGION, Script, Stage, picture, screenshot, wait_for_activity};

const PLAIN: ScreenCommand = ScreenCommand::TakeScreenshot;
const EDIT: ScreenCommand = ScreenCommand::EditScreenshot;

#[test]
fn keys_do_nothing_while_a_region_is_being_marked() {
    let gate = Gate::default();
    let user = gate.clone();
    let script = Script {
        take: Box::new(move || {
            user.pass();
            Ok(Some(screenshot(REGION)))
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(PLAIN);
    gate.wait_for_visitors(1);
    assert!(service.activity().picking);
    for command in [PLAIN, EDIT, ScreenCommand::ToggleVideo] {
        service.send(command);
    }
    gate.open();
    service.stop(ExportsAtExit::Finish);
    assert_eq!(stage.lines("SHOT_START").len(), 1);
    assert_eq!(stage.lines("SHOT_SAVED").len(), 1);
    assert_eq!((stage.count("select_region"), stage.count("start_annotation_session")), (0, 0));
    let keys = [
        "KEY          | screenshot hotkey pressed (plain)",
        "KEY          | screenshot hotkey pressed (plain)",
        "KEY          | screenshot-edit hotkey pressed",
        "KEY          | video hotkey pressed",
    ];
    assert_eq!(stage.lines("KEY"), keys);
}

/// An editor needs a while to start. The user must not notice that.
#[test]
fn the_editor_gets_ready_while_a_region_is_being_marked() {
    let ready = Gate::default();
    let user = ready.clone();
    let script = Script {
        prepare_editor: Box::new(move || ready.open()),
        take: Box::new(move || {
            user.pass();
            Ok(Some(screenshot(REGION)))
        }),
        end_unused_editor: Box::new(|| panic!("this editor has got a picture")),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    stage.wait_for_lines("SHOT_SAVED", 1);
    assert_eq!(stage.lines("SHOT_ERROR"), Vec::<String>::new());
}

#[test]
fn an_editor_ends_when_no_picture_comes() {
    type Take = fn() -> Result<Option<Screenshot>, ScreenError>;
    let cancelled: Take = || Ok(None);
    let empty: Take = || Ok(Some(screenshot(Rect { width: 0, ..REGION })));
    let failed: Take = || Err(ScreenError::new("no screen"));
    let crashed: Take = || panic!("this panic belongs to the test");
    for take in [cancelled, empty, failed, crashed] {
        let gate = Gate::default();
        gate.open();
        let end = gate.clone();
        let script = Script {
            take: Box::new(take),
            end_unused_editor: Box::new(move || end.pass()),
            ..Script::default()
        };
        let stage = Stage::new(script);
        let service = stage.start();
        service.send(EDIT);
        gate.wait_for_visitors(1);
        assert_eq!(stage.count("start_annotation_session"), 0);
    }
}

#[test]
fn a_plain_screenshot_needs_no_editor() {
    let prepare_editor = Box::new(|| panic!("nobody needs an editor"));
    let stage = Stage::new(Script { prepare_editor, ..Script::default() });
    let service = stage.start();
    service.send(PLAIN);
    stage.wait_for_popup("Screenshot Saved");
}

/// The paths of all pictures that were written, in this order. They begin in the output folder.
fn written_pictures(stage: &Stage) -> Vec<String> {
    let entries = stage.entries();
    let written = entries.iter().filter(|entry| entry[0] == "save_png").filter_map(|entry| entry[2].as_str());
    written.map(|path| path.replace('\\', "/").replace("<OUT>/", "")).collect()
}

fn note(name: Option<&str>) -> NotePicture {
    NotePicture { image: picture(4, 3), note_name: name.map(str::to_owned) }
}

/// An editor that returns the same pictures every time.
fn pictures_of(names: &[Option<&str>]) -> Script {
    let notes: Vec<_> = names.iter().copied().map(note).collect();
    let pictures = move || EditorOutcome::Pictures { notes: notes.clone(), delivery: Delivery::PathOfFirst };
    Script { edit: Box::new(move || Ok(pictures())), ..Script::default() }
}

#[test]
fn pictures_of_notes_get_the_recorded_names() {
    for Case { index, input, output } in load(env!("CARGO_MANIFEST_DIR"), "png_series_files") {
        // `A` and `a` are the same name only for Windows.
        if input["note_names"] == json!(["A", "a"]) && !cfg!(windows) {
            continue;
        }
        let names: Vec<_> = match input["note_names"].as_array() {
            Some(names) => names.iter().map(Value::as_str).collect(),
            None => vec![None],
        };
        let stage = Stage::new(pictures_of(&names));
        fs::create_dir(stage.output()).unwrap();
        for file in input["existing_files"].as_array().unwrap() {
            fs::write(stage.output().join(file.as_str().unwrap()), "old").unwrap();
        }
        let service = stage.start();
        service.send(EDIT);
        stage.wait_for_popup("Screenshot Saved");
        assert_eq!(json!(written_pictures(&stage)), output["written_in_order"], "case {index}");
    }
}

#[test]
fn notes_are_saved_beside_the_clean_picture() {
    for Case { index, input, output } in load(env!("CARGO_MANIFEST_DIR"), "screenshot_folder") {
        let is_edited = input["edit"] == true;
        let recorded =
            output["annotations_json_b64"].as_str().map(|text| BASE64_STANDARD.decode(text).unwrap());
        if is_edited && recorded.is_none() {
            // An editor that saves the clean picture always has a text for the notes, too.
            continue;
        }
        let annotations = recorded.clone().unwrap_or_default();
        let project =
            move || EditorOutcome::Project { image: picture(4, 3), annotations: annotations.clone() };
        let stage = Stage::new(Script { edit: Box::new(move || Ok(project())), ..Script::default() });
        let service = stage.start();
        service.send(if is_edited { EDIT } else { PLAIN });
        stage.wait_for_lines("SHOT_SAVED", 1);
        assert_eq!(json!(written_pictures(&stage)), output["saved_paths"], "case {index}");
        let folder = output["folder"].as_str().unwrap();
        let files = output["files"].as_array().unwrap().iter();
        let files: Vec<_> = files.map(|file| format!("{folder}/{}", file.as_str().unwrap())).collect();
        assert_eq!(stage.saved(), (files, vec![folder.to_owned()]), "case {index}");
        let saved = fs::read(stage.output().join(folder).join("annotations.json")).ok();
        assert_eq!(saved, recorded, "case {index}");
    }
}

#[test]
fn a_picture_stays_when_its_notes_cannot_be_saved() {
    let script = Script {
        save_picture: Box::new(|path| fs::create_dir(path.with_file_name("annotations.json"))),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    let popup = stage.wait_for_popup("Screenshot Failed");
    let message = popup["message"].as_str().unwrap();
    assert!(message.starts_with("Could not save the screenshot: "), "{message}");
    let picture = r"<OUT>\screenshot_edited_20260304_050607\screenshot.png";
    assert_eq!(popup["detail"], format!("Saved before the error: {picture}"));
    assert_eq!((stage.count("sound"), stage.count("clipboard_copy")), (0, 0));
}

#[test]
fn a_full_disk_stops_a_series_of_pictures() {
    let count = AtomicUsize::new(0);
    let script = Script {
        save_picture: Box::new(move |_| {
            if count.fetch_add(1, Ordering::Relaxed) < 2 { Ok(()) } else { Err(io::Error::other("full")) }
        }),
        ..pictures_of(&[Some("a"), Some("b"), Some("c"), Some("d")])
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    let popup = stage.wait_for_popup("Screenshot Failed");
    assert_eq!(popup["message"], "Could not save the screenshot: full");
    let saved = r"<OUT>\screenshot_a_20260304_050607.png, <OUT>\screenshot_b_20260304_050607.png";
    assert_eq!(popup["detail"], format!("Saved before the error: {saved}"));
    assert_eq!(stage.count("save_png"), 3);
}

/// Every useless answer of an editor, and what the log says about it.
#[test]
fn a_picture_is_saved_without_notes_when_the_editor_fails() {
    type Edit = fn() -> Result<EditorOutcome, ScreenError>;
    let no_pictures: Edit = || Ok(EditorOutcome::Pictures { notes: Vec::new(), delivery: Delivery::Files });
    let damaged: Edit = || Ok(EditorOutcome::Project { image: picture(4, 3), annotations: b"{".into() });
    let crashed: Edit = || panic!("this panic belongs to the test");
    let answers = [
        (no_pictures, "the editor returned no picture"),
        (damaged, "the annotations are damaged: "),
        (crashed, "internal error: this panic belongs to the test"),
    ];
    for (edit, reason) in answers {
        let stage = Stage::new(Script { edit: Box::new(edit), ..Script::default() });
        let service = stage.start();
        service.send(EDIT);
        let popup = stage.wait_for_popup("Screenshot Saved, Annotator Failed");
        let message = popup["message"].as_str().unwrap();
        assert!(message.starts_with(&format!("Annotator failed before saving: {reason}")), "{message}");
        assert_eq!(written_pictures(&stage), ["screenshot_20260304_050607/screenshot.png"]);
        let line = &stage.lines("SHOT_ERROR")[0];
        assert!(line.starts_with(&format!("SHOT_ERROR   | annotator session failed: {reason}")), "{line}");
    }
}

#[test]
fn one_popup_tells_that_editor_and_disk_have_failed() {
    let script = Script {
        open_editor: Box::new(|| Err(ScreenError::new("no window"))),
        save_picture: Box::new(|_| Err(io::Error::other("full"))),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    let popup = stage.wait_for_popup("Screenshot Failed");
    assert_eq!(popup["message"], "Could not launch the annotator: no window");
    assert_eq!(popup["subject"], "annotated-screenshot");
    assert_eq!(popup["detail"], "Could not save the screenshot: full");
    wait_for_activity(&service, |activity| activity == ScreenActivity::default());
}

#[test]
fn the_next_key_works_after_a_panic() {
    const REASON: &str = "internal error: this panic belongs to the test";
    let count = AtomicUsize::new(0);
    let script = Script {
        take: Box::new(move || {
            assert!(count.fetch_add(1, Ordering::Relaxed) > 0, "this panic belongs to the test");
            Ok(Some(screenshot(REGION)))
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(PLAIN);
    let popup = stage.wait_for_popup("Screenshot Failed");
    assert_eq!(popup["message"], format!("The screenshot could not be taken: {REASON}"));
    assert_eq!(popup["subject"], "plain");
    let line = format!("SHOT_ERROR   | handler for ev=shot_plain failed: {REASON}");
    assert_eq!(stage.lines("SHOT_ERROR"), [line]);
    service.send(PLAIN);
    stage.wait_for_popup("Screenshot Saved");
}

/// What was saved last must be in the clipboard at the end, so nothing may come between a picture and its
/// path.
#[test]
fn pictures_of_several_editors_are_saved_one_after_the_other() {
    const EDITORS: usize = 6;
    let gate = Gate::default();
    let user = gate.clone();
    let script = Script {
        edit: Box::new(move || {
            user.pass();
            Ok(EditorOutcome::Project { image: picture(4, 3), annotations: b"{}".into() })
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    for count in 1..=EDITORS {
        service.send(EDIT);
        gate.wait_for_visitors(count);
    }
    assert_eq!(service.activity(), ScreenActivity { open_editors: EDITORS, ..ScreenActivity::default() });
    gate.open();
    stage.wait_for_lines("SHOT_SAVED", EDITORS);
    let mut entries = stage.entries();
    entries.retain(|entry| ["save_png", "sound", "clipboard_copy"].iter().any(|name| entry[0] == *name));
    assert_eq!(entries.len(), 3 * EDITORS);
    for entries in entries.chunks(3) {
        let picture = entries[0][2].as_str().unwrap();
        assert_eq!(entries[1], json!(["sound", "shutter"]));
        assert_eq!(entries[2], json!(["clipboard_copy", picture.trim_end_matches(r"\screenshot.png")]));
    }
}

/// Keeps the lines with their durations.
#[derive(Default)]
struct KeptLog(Mutex<Vec<String>>);

impl ActivityLog for KeptLog {
    fn write(&self, _severity: Severity, line: &str) {
        lock(&self.0).push(line.to_owned());
    }
}

struct LongSound;

impl LongSound {
    /// A small picture takes much less.
    const LENGTH: Duration = Duration::from_secs(2);
}

impl CuePlayer for LongSound {
    fn play(&self, _cue: Cue) {
        thread::sleep(Self::LENGTH);
    }
}

#[test]
fn the_time_for_encoding_does_not_contain_the_sound() {
    let stage = Stage::new(Script::default());
    let log = Arc::new(KeptLog::default());
    let ports = ScreenPorts { log: Arc::<KeptLog>::clone(&log), cues: Arc::new(LongSound), ..stage.ports() };
    let service = ScreenService::start(stage.options(), ports).unwrap();
    service.send(PLAIN);
    stage.wait_for_popup("Screenshot Saved");
    let lines = lock(&log.0);
    let saved = lines.iter().find(|line| line.starts_with("SHOT_SAVED")).unwrap();
    let (_, encoding) = saved.split_once("encode=").unwrap();
    let (milliseconds, _) = encoding.split_once(" ms").unwrap();
    assert!(milliseconds.parse::<f64>().unwrap() < LongSound::LENGTH.as_secs_f64() * 1000.0, "{saved}");
}
