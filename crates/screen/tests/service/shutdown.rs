use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use serde_json::json;
use tool_core::screen::{EditorOutcome, ExportsAtExit, ScreenCommand, ScreenControl, ScreenError};
use tool_core::stop_switch::StopSwitch;
use tool_screen::ScreenService;

use crate::service::stage::{Gate, LIMIT, Script, Stage, picture};

const VIDEO: ScreenCommand = ScreenCommand::ToggleVideo;
const EDIT: ScreenCommand = ScreenCommand::EditScreenshot;

/// Waits until the export is given up or the gate is opened.
fn export_until(gate: &Gate, stop: &StopSwitch) -> Result<(), ScreenError> {
    let given_up = gate.clone();
    stop.on_stop(move || given_up.open());
    gate.pass();
    if stop.is_stopped() { Err(ScreenError::new("stopped")) } else { Ok(()) }
}

/// A service that is just saving a recording.
fn start_export(gate: &Gate) -> (Arc<Stage>, Arc<ScreenService>) {
    let disk = gate.clone();
    let script = Script { export: Box::new(move |stop| export_until(&disk, stop)), ..Script::default() };
    let stage = Stage::new(script);
    let service = Arc::new(stage.start());
    service.send(VIDEO);
    stage.wait_for_lines("VIDEO_START", 1);
    service.send(VIDEO);
    gate.wait_for_visitors(1);
    (stage, service)
}

/// Stops the service in another thread, as the program does it. The channel is closed at the end of that.
fn stop_in_background(service: &Arc<ScreenService>) -> mpsc::Receiver<()> {
    let service = Arc::clone(service);
    let (sender, stopped) = mpsc::channel();
    thread::spawn(move || {
        service.stop(ExportsAtExit::Finish);
        // The test may already have failed.
        let _ = sender.send(());
    });
    stopped
}

#[test]
fn the_end_of_the_program_waits_for_an_export() {
    let gate = Gate::default();
    let (stage, service) = start_export(&gate);
    let stopped = stop_in_background(&service);
    let popup = stage.wait_for_popup("Saving Recording");
    assert_eq!(popup["ok"], true);
    assert!(stopped.try_recv().is_err());
    gate.open();
    stopped.recv_timeout(LIMIT).unwrap();
    assert_eq!(stage.lines("VIDEO_END").len(), 1);
    assert_eq!(stage.lines("SCREEN_STOP"), Vec::<String>::new());
}

#[test]
fn a_second_stop_gives_the_export_up() {
    let gate = Gate::default();
    let (stage, service) = start_export(&gate);
    let stopped = stop_in_background(&service);
    stage.wait_for_popup("Saving Recording");
    service.stop(ExportsAtExit::Abandon);
    stopped.recv_timeout(LIMIT).unwrap();
    let line = r"VIDEO_CANCEL | export abandoned path=<OUT>\20260304_050607";
    assert_eq!(stage.lines("VIDEO_CANCEL"), [line]);
    assert_eq!((stage.count("toast"), stage.lines("VIDEO_END").len()), (1, 0));
    // The empty folder is gone as well.
    assert_eq!(stage.saved(), (Vec::new(), Vec::new()));
}

/// The last frames of a recording can take longer than anything else at the end of the program.
#[test]
fn a_recording_on_a_slow_disk_is_saved() {
    let script = Script {
        finish_recording: Box::new(|| {
            thread::sleep(Duration::from_millis(2500));
            Ok((3, None))
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(VIDEO);
    stage.wait_for_lines("VIDEO_START", 1);
    service.stop(ExportsAtExit::Finish);
    assert_eq!(stage.lines("VIDEO_END").len(), 1);
    assert_eq!(stage.lines("SCREEN_STOP"), Vec::<String>::new());
}

#[test]
fn a_running_recording_can_be_discarded() {
    let stage = Stage::new(Script::default());
    let service = stage.start();
    service.send(VIDEO);
    stage.wait_for_lines("VIDEO_START", 1);
    let count = stage.entries().len();
    service.stop(ExportsAtExit::Abandon);
    let expected = [
        json!(["recorder.discard"]),
        json!(["border.hide"]),
        json!(["log", "INFO", "VIDEO_CANCEL | recording discarded at exit"]),
    ];
    assert_eq!(stage.entries()[count..], expected);
}

#[test]
fn a_dropped_service_discards_the_recording() {
    let stage = Stage::new(Script::default());
    let service = stage.start();
    service.send(VIDEO);
    stage.wait_for_lines("VIDEO_START", 1);
    drop(service);
    assert_eq!(stage.lines("VIDEO_CANCEL"), ["VIDEO_CANCEL | recording discarded at exit"]);
}

/// The picker may open just after it was cancelled. It must not stay open then.
#[test]
fn a_picker_that_opens_late_is_closed_as_well() {
    let picker = |gate: &Gate| {
        let (gate, count) = (gate.clone(), AtomicUsize::new(0));
        // Only the third call finds an open picker.
        let cancel = move || {
            if count.fetch_add(1, Ordering::Relaxed) == 2 {
                gate.open();
            }
        };
        Box::new(cancel)
    };

    let gate = Gate::default();
    let user = gate.clone();
    let script = Script {
        take: Box::new(move || {
            user.pass();
            Ok(None)
        }),
        cancel: picker(&gate),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    gate.wait_for_visitors(1);
    service.stop(ExportsAtExit::Finish);
    assert_eq!(stage.lines("SHOT_CANCEL"), ["SHOT_CANCEL  | selection aborted (mode=edit)"]);

    let gate = Gate::default();
    let user = gate.clone();
    let script = Script {
        pick: Box::new(move || {
            user.pass();
            Ok(None)
        }),
        cancel: picker(&gate),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(VIDEO);
    gate.wait_for_visitors(1);
    service.stop(ExportsAtExit::Finish);
    assert_eq!(stage.lines("VIDEO_CANCEL"), ["VIDEO_CANCEL | selection aborted"]);
}

/// Stops the service while an editor is open, which then ends with this answer.
fn stop_with_open_editor(
    answer: impl Fn() -> Result<EditorOutcome, ScreenError> + Send + Sync + 'static,
) -> Arc<Stage> {
    let gate = Gate::default();
    let (user, end) = (gate.clone(), gate.clone());
    let script = Script {
        edit: Box::new(move || {
            user.pass();
            answer()
        }),
        close_editors: Box::new(move || end.open()),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    gate.wait_for_visitors(1);
    service.stop(ExportsAtExit::Finish);
    stage
}

#[test]
fn an_open_editor_is_closed_without_saving() {
    let stage = stop_with_open_editor(|| Ok(EditorOutcome::Discarded));
    assert_eq!(stage.lines("SHOT_CANCEL"), ["SHOT_CANCEL  | annotation aborted"]);
    assert_eq!(stage.saved().0, Vec::<String>::new());
}

#[test]
fn an_editor_that_is_just_saving_may_finish() {
    let stage = stop_with_open_editor(|| {
        Ok(EditorOutcome::Project { image: picture(4, 3), annotations: b"{}".into() })
    });
    let folder = "screenshot_edited_20260304_050607";
    assert_eq!(stage.saved().0, [format!("{folder}/annotations.json"), format!("{folder}/screenshot.png")]);
    assert_eq!((stage.lines("SHOT_SAVED").len(), stage.count("toast")), (1, 1));
}

/// The user has closed the program with the picture still open, so nobody wants it any more.
#[test]
fn an_editor_that_fails_at_the_end_of_the_program_saves_nothing() {
    let stage = stop_with_open_editor(|| Err(ScreenError::new("closed")));
    assert_eq!(stage.lines("SHOT_ERROR"), ["SHOT_ERROR   | annotator session failed: closed"]);
    assert_eq!((stage.count("toast"), stage.count("save_png")), (0, 0));
}

/// Takes as long as the program is willing to wait.
#[test]
fn a_picker_that_hangs_does_not_keep_the_program_alive() {
    let gate = Gate::default();
    let user = gate.clone();
    let script = Script {
        take: Box::new(move || {
            user.pass();
            Ok(None)
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    service.send(EDIT);
    gate.wait_for_visitors(1);
    service.stop(ExportsAtExit::Finish);
    assert_eq!(stage.lines("SCREEN_STOP"), ["SCREEN_STOP  | the worker has not ended in time"]);
    gate.open();
    stage.wait_for_lines("SHOT_CANCEL", 1);
}
