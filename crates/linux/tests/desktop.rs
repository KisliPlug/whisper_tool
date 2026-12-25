//! Trials with the real tools, for somebody who watches the desktop:
//! `cargo test -p tool-linux --test all desktop:: -- --ignored --nocapture --test-threads 1`

#![cfg(unix)]

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::clipboard::Clipboard;
use tool_core::config::InsertMode;
use tool_core::cue::{Cue, CuePlayer};
use tool_core::insertion::{InsertOptions, InsertOutcome};
use tool_core::notification::Notification;
use tool_linux::{CueThread, SystemClipboard, focus_guard, notifier, screenshot_source, text_output};

struct Terminal;

impl ActivityLog for Terminal {
    fn write(&self, severity: Severity, line: &str) {
        println!("{severity:?} {line}");
    }
}

/// Six different sounds.
#[test]
#[ignore = "needs a desktop"]
fn every_cue_can_be_heard() {
    let voice = [Cue::VoiceStart, Cue::VoiceStop, Cue::VoiceError];
    let screen = [Cue::VideoStart, Cue::VideoStop, Cue::Shutter];
    let cues = CueThread::start().unwrap();
    for cue in [voice, screen].concat() {
        println!("{cue:?}");
        cues.play(cue);
        thread::sleep(Duration::from_secs(1));
    }
}

/// The popup has the title `-Title` and the text `-<b>bold</b> &amp; C:\new`, exactly like this.
#[test]
#[ignore = "needs a desktop"]
fn a_popup_shows_its_text_as_it_is() {
    notifier(Arc::new(Terminal)).show(Notification::success("-Title", r"-<b>bold</b> &amp; C:\new"));
}

/// Afterwards the text can be pasted, although the program that has copied it is gone.
#[test]
#[ignore = "needs a desktop"]
fn a_copied_text_outlives_the_program() {
    SystemClipboard::new().set_text("Copied by a test: Привет").unwrap();
}

/// Click into an editor or a terminal within five seconds. The text appears there.
#[test]
#[ignore = "needs a desktop"]
fn a_text_is_pasted_into_the_window() {
    let options = InsertOptions { mode: InsertMode::Typing, paste_hotkey: String::new() };
    let output = text_output(options, Arc::new(SystemClipboard::new()), Arc::new(Terminal)).unwrap();
    thread::sleep(Duration::from_secs(5));
    let target = output.capture_target();
    println!("window: {target:?}");
    assert_eq!(output.insert("Pasted by a test: Привет", target), InsertOutcome::Sent);
}

/// Needs Hyprland. `hyprctl getoption misc:focus_on_activate` gives the same value before and after it.
#[test]
#[ignore = "needs a desktop"]
fn the_focus_lock_leaves_nothing_behind() {
    let guard = focus_guard(Arc::new(Terminal));
    let report = guard.enable();
    println!("{}", report.log_line);
    assert_eq!(report.severity, Severity::Info);
    println!("{:?}", guard.restore());
}

/// Needs Wayland. Mark a region, press Esc in a second trial, and only click in a third one.
#[test]
#[ignore = "needs a desktop"]
fn a_region_can_be_marked() {
    match screenshot_source().take().unwrap() {
        Some(screenshot) => println!("{} x {} pixels", screenshot.image.width, screenshot.image.height),
        None => println!("cancelled"),
    }
}
