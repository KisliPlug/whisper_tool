use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tool_core::screen::{ExportsAtExit, Rect, ScreenActivity, ScreenCommand, ScreenControl, ScreenError};
use tool_screen::video::limited_file::LimitedFile;
use tool_screen::video::recorder::ScreenRecorder;
use tool_screen::{Components, ScreenService};

use crate::service::stage::{Gate, Script, Stage, wait_for_activity};

const VIDEO: ScreenCommand = ScreenCommand::ToggleVideo;
const RECORDING: ScreenActivity =
    ScreenActivity { picking: false, recording: true, exporting: false, open_editors: 0 };

/// Starts the recording with this number.
fn start_recording(stage: &Stage, service: &ScreenService, number: usize) {
    service.send(VIDEO);
    stage.wait_for_lines("VIDEO_START", number);
}

#[test]
fn all_keys_work_during_an_export() {
    let gate = Gate::default();
    let disk = gate.clone();
    let script = Script {
        export: Box::new(move |_| {
            disk.pass();
            Ok(())
        }),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    start_recording(&stage, &service, 1);
    assert_eq!(service.activity(), RECORDING);
    service.send(VIDEO);
    gate.wait_for_visitors(1);
    assert_eq!(service.activity(), ScreenActivity { exporting: true, ..ScreenActivity::default() });

    service.send(ScreenCommand::TakeScreenshot);
    stage.wait_for_popup("Screenshot Saved");
    service.send(ScreenCommand::EditScreenshot);
    stage.wait_for_popup("Annotated Screenshot Saved");
    start_recording(&stage, &service, 2);
    // The thread of the editor ends a moment after its popup.
    wait_for_activity(&service, |activity| activity == ScreenActivity { exporting: true, ..RECORDING });
    service.send(VIDEO);
    // The second recording is exported at the same time as the first one.
    gate.wait_for_visitors(2);
    assert_eq!(stage.lines("VIDEO_END"), Vec::<String>::new());

    gate.open();
    stage.wait_for_lines("VIDEO_END", 2);
    service.stop(ExportsAtExit::Finish);
    let (_, folders) = stage.saved();
    let expected = [
        "20260304_050607",
        "20260304_050607_2",
        "screenshot_20260304_050607",
        "screenshot_edited_20260304_050607",
    ];
    assert_eq!(folders, expected);
}

/// Ends a recording as a screen does that cannot be read any more.
fn end_recording(stage: &Stage, index: usize) {
    let end = stage.ends_of_recordings.lock().expect("no panic with the lock").remove(index);
    end();
}

#[test]
fn a_recording_that_ends_by_itself_is_saved() {
    let script = Script {
        finish_recording: Box::new(|| Ok((3, Some(ScreenError::new("the monitor is gone"))))),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    start_recording(&stage, &service, 1);
    end_recording(&stage, 0);
    let popup = stage.wait_for_popup("Recording Saved");
    assert_eq!(popup["ok"], false);
    assert_eq!(popup["detail"], "The recording ended early: the monitor is gone");
    assert_eq!(stage.lines("VIDEO_ERROR"), ["VIDEO_ERROR  | recording ended early: the monitor is gone"]);
    assert_eq!(stage.lines("VIDEO_END").len(), 1);
    // The key starts the next one, although nobody has pressed it to end the first one.
    start_recording(&stage, &service, 2);
}

#[test]
fn a_recording_that_breaks_at_once_says_why() {
    let script = Script {
        finish_recording: Box::new(|| Ok((0, Some(ScreenError::new("the monitor is gone"))))),
        ..Script::default()
    };
    let stage = Stage::new(script);
    let service = stage.start();
    start_recording(&stage, &service, 1);
    end_recording(&stage, 0);
    let popup = stage.wait_for_popup("Recording Failed");
    assert_eq!(popup["message"], "No frames were captured for this recording.");
    assert_eq!(popup["detail"], "the monitor is gone");
    assert_eq!(stage.saved().1, Vec::<String>::new());
}

/// The key and the end of the recording can come at the same moment.
#[test]
fn a_late_message_about_the_end_does_not_end_the_next_recording() {
    let stage = Stage::new(Script::default());
    let service = stage.start();
    start_recording(&stage, &service, 1);
    service.send(VIDEO);
    stage.wait_for_popup("Recording Saved");
    start_recording(&stage, &service, 2);
    end_recording(&stage, 0);
    // The worker gets this one later, so it has already dealt with the message.
    service.send(ScreenCommand::TakeScreenshot);
    stage.wait_for_lines("SHOT_IGNORED", 1);
    assert_eq!(stage.count("recorder.stop"), 1);
    assert!(service.activity().recording);
}

#[test]
fn an_unusable_frame_rate_is_replaced() {
    for (frame_rate, shown) in [(0.0, "0"), (-3.0, "-3"), (f64::NAN, "NaN"), (f64::INFINITY, "inf")] {
        let stage = Stage::new(Script { frame_rate, ..Script::default() });
        let service = stage.start();
        let warning = format!("VIDEO_WARN   | screen.video_fps={shown} cannot be used, using 15");
        assert_eq!(stage.lines("VIDEO_WARN"), [warning]);
        start_recording(&stage, &service, 1);
        let entries = stage.entries();
        let start = entries.iter().find(|entry| entry[0] == "make_video_recorder").unwrap();
        assert_eq!(start[2], 15);
    }
}

#[test]
fn a_system_without_recordings_says_so() {
    const REASON: &str = "Screen recording is only available on Windows.";
    let stage = Stage::new(Script { has_video: false, ..Script::default() });
    let service = stage.start();
    for count in 1..=2 {
        service.send(VIDEO);
        stage.wait_until(|entries| entries.iter().filter(|entry| entry[0] == "toast").count() == count);
        wait_for_activity(&service, |activity| activity == ScreenActivity::default());
    }
    assert_eq!(stage.wait_for_popup("Recording Failed")["message"], REASON);
    assert_eq!(stage.lines("VIDEO_ERROR"), vec![format!("VIDEO_ERROR  | {REASON}"); 2]);
    service.stop(ExportsAtExit::Finish);
}

/// Only the screen itself is a fake here.
#[test]
fn a_recording_becomes_files() {
    let region = Rect { x: 5, y: 6, width: 40, height: 30 };
    let script = Script { pick: Box::new(move || Ok(Some(region))), frame_rate: 100.0, ..Script::default() };
    let stage = Stage::new(script);
    let service = ScreenService::start(stage.options(), stage.ports()).unwrap();
    start_recording(&stage, &service, 1);
    stage.wait_until(|entries| entries.iter().filter(|entry| entry[0] == "grab").count() >= 5);
    service.send(VIDEO);
    let popup = stage.wait_for_popup("Recording Saved");
    assert_eq!(
        popup["message"],
        "GIF and frame grid saved, MP4 is missing. Folder path copied to clipboard."
    );
    assert_eq!(popup["detail"], "MP4: ffmpeg was not found");
    let (files, _) = stage.saved();
    assert_eq!(files, ["20260304_050607/frames.png", "20260304_050607/recording.gif"]);
}

/// Only the screen and the space on the disk are fakes here.
#[test]
fn a_recording_ends_while_there_is_room_for_its_files() {
    const SMALLEST_RESERVE: u64 = 2 << 30;
    let region = Rect { x: 5, y: 6, width: 40, height: 30 };
    let script = Script { pick: Box::new(move || Ok(Some(region))), frame_rate: 100.0, ..Script::default() };
    let stage = Stage::new(script);
    let (options, ports) = (stage.options(), stage.ports());
    let capture = Arc::clone(&ports.video.as_ref().unwrap().capture);
    let recorder = ScreenRecorder::with_spool(capture, || {
        // The first question comes before the first frame, and the fifth frame does not fit any more.
        let space = AtomicU64::new(SMALLEST_RESERVE + 4);
        let free_space = move || Some(space.fetch_sub(1, Ordering::Relaxed));
        Ok(Box::new(LimitedFile::new(Cursor::new(Vec::new()), free_space)?))
    });
    let components =
        Components { recorder: Some(Box::new(recorder)), ..Components::standard(&options, &ports) };
    let service = ScreenService::start_with(options, ports, components).unwrap();
    service.send(VIDEO);
    let popup = stage.wait_for_popup("Recording Saved");
    let detail = "The recording ended early: frames could not be stored: the disk is almost full\n\
                  MP4: ffmpeg was not found";
    assert_eq!(popup["detail"], detail);
    assert!(stage.lines("VIDEO_END")[0].starts_with("VIDEO_END    | frames=4 "));
    let (files, _) = stage.saved();
    assert_eq!(files, ["20260304_050607/frames.png", "20260304_050607/recording.gif"]);
}
