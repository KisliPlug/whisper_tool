//! Checks that need a screen, a mouse and a person in front of them. Run them one at a time:
//! `cargo test -p tool-capture --test all desktop:: -- --ignored --test-threads 1 --nocapture`
#![cfg(windows)]

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tool_capture::{region_border, region_capture, region_picker, screenshot_source};
use tool_core::activity_log::{ActivityLog, Severity};
use tool_core::screen::Rect;
use windows_sys::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// The manifest does this for the application.
fn use_physical_pixels() {
    // SAFETY: the call has no conditions. It fails when an earlier test has made it already.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn open_gdi_objects() -> u32 {
    // SAFETY: the handle of the own process is always valid.
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

struct PrintedLog;

impl ActivityLog for PrintedLog {
    fn write(&self, _: Severity, line: &str) {
        println!("{line}");
    }
}

/// Mark a region with two clicks. The picture has its size, and menus that were open are in it.
#[test]
#[ignore = "needs a desktop"]
fn frozen_screen_is_marked_by_hand() {
    use_physical_pixels();
    let source = screenshot_source(Arc::new(PrintedLog));
    let screenshot = source.take().unwrap().expect("mark a region instead of cancelling");
    println!("{:?}", screenshot.region);
    let Rect { width, height, .. } = screenshot.region;
    assert_eq!((screenshot.image.width, screenshot.image.height), (width, height));
    assert_eq!(screenshot.image.pixels.len(), width as usize * height as usize * 3);
}

/// Mark a region with two clicks. The border appears around it for three seconds, does not take the
/// keyboard, and the first picture shows neither the picker nor the border.
#[test]
#[ignore = "needs a desktop"]
fn live_region_is_marked_by_hand() {
    use_physical_pixels();
    let region = region_picker().pick().unwrap().expect("mark a region instead of cancelling");
    println!("{region:?}");
    let mut grabber = region_capture().open(region).unwrap();
    let mut first = vec![0; region.width as usize * region.height as usize * 3];
    grabber.grab(&mut first).unwrap();
    let border = region_border().show(region).unwrap();
    thread::sleep(Duration::from_secs(3));
    let mut last = vec![0; first.len()];
    grabber.grab(&mut last).unwrap();
    drop(border);
    // With the picker still in front of it, the first picture would be much darker than the last one.
    let average = |rgb: &[u8]| rgb.iter().map(|value| u64::from(*value)).sum::<u64>() / rgb.len() as u64;
    println!("average brightness: {} at first, {} at last", average(&first), average(&last));
}

/// Another thread calls `cancel` while `wait` is waiting.
fn cancel_during(cancel: impl Fn() + Sync, wait: impl Fn()) {
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(500));
            cancel();
        });
        wait();
    });
}

fn assert_that_no_handles_are_kept(attempt: impl Fn()) {
    let repeat = |times| (0..times).for_each(|_| attempt());
    // For the first windows of a program Windows creates some objects of its own, and keeps them.
    repeat(5);
    let before = open_gdi_objects();
    repeat(10);
    assert_eq!(open_gdi_objects(), before);
}

/// The screen flickers, without any input. Only on the desktop that the monitor shows: from any other
/// one Windows lets no program read the screen.
#[test]
#[ignore = "needs a desktop"]
fn cancelled_screenshots_keep_no_handles() {
    use_physical_pixels();
    let source = screenshot_source(Arc::new(PrintedLog));
    assert_that_no_handles_are_kept(|| {
        cancel_during(|| source.cancel(), || assert!(source.take().unwrap().is_none()));
    });
}

/// The screen becomes darker and brighter again, without any input.
#[test]
#[ignore = "needs a desktop"]
fn cancelled_pickers_keep_no_handles() {
    use_physical_pixels();
    let picker = region_picker();
    assert_that_no_handles_are_kept(|| {
        cancel_during(|| picker.cancel(), || assert!(picker.pick().unwrap().is_none()));
    });
}
