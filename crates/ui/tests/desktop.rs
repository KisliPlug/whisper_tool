//! Checks that need a desktop and a person in front of it. Run them one at a time:
//! `cargo test -p tool-ui --test all desktop:: -- --ignored --test-threads 1 --nocapture`
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{env, process, thread};

use tool_core::input_level::InputLevel;
use tool_core::notification::{Notification, Notifier};
use tool_core::recording_indicator::RecordingIndicator;
use tool_core::recording_mode::RecordingMode;
use tool_core::tray::{
    BalloonKind, MicrophoneChoice, MicrophoneMenu, MicrophoneName, Tray, TrayCommand, TrayStatus,
};
use tool_ui::{TrayPaths, Ui, UiOptions, UiThread};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// The time between two values of the microphone.
const STEP: Duration = Duration::from_millis(30);

/// The manifest does this for the application.
fn use_physical_pixels() {
    // SAFETY: the call has no conditions. It fails when an earlier test has made it already.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

struct Application {
    ui: Ui,
    level: Arc<InputLevel>,
    commands: Receiver<TrayCommand>,
}

/// Runs the user interface on this thread until `work` has asked it to end.
fn run_with<T: Send + 'static>(work: impl FnOnce(&Application) -> T + Send + 'static) -> T {
    use_physical_pixels();
    let folder = env::temp_dir();
    let log = folder.join("missing.log");
    let paths = TrayPaths {
        logs_folder: folder.clone(),
        output_folder: folder,
        activity_log: log.clone(),
        stdout_log: log.clone(),
        stderr_log: log.clone(),
        tray_log: log,
    };
    let level = Arc::<InputLevel>::default();
    let (sender, commands) = mpsc::channel();
    // Nobody needs a command after the end of the application.
    let on_command = Box::new(move |command| drop(sender.send(command)));
    let ui_thread = UiThread::new(UiOptions { level: Arc::clone(&level), paths, on_command }).unwrap();
    let application = Application { ui: ui_thread.handle(), level, commands };
    let worker = thread::spawn(move || {
        let result = work(&application);
        application.ui.quit();
        result
    });
    ui_thread.run().unwrap();
    worker.join().unwrap()
}

/// Like the voice of somebody who speaks.
fn level_of_speech(step: u32) -> f32 {
    (step as f32 / 8.0).sin().abs() * 0.1
}

/// Do not touch the computer for six seconds. The icon, a balloon, the recording indicator with a moving
/// wave and a popup above it appear and disappear. The keyboard stays with the window that has it.
#[test]
#[ignore = "needs a desktop"]
fn windows_appear_without_taking_the_keyboard() {
    // SAFETY: the function has no conditions.
    let window_in_use = || unsafe { GetForegroundWindow() } as usize;
    let before = window_in_use();
    let stayed = run_with(move |Application { ui, level, .. }| {
        ui.set_status(TrayStatus::Running { process_id: process::id() });
        ui.balloon(
            "Whisper started",
            "The speech model is loading. The keys work when it is ready.",
            BalloonKind::Info,
        );
        RecordingIndicator::show(ui, RecordingMode::Voice, Some("Microphone (HP 320 FHD Webcam)"));
        let saved = Notification::success("Screenshot Saved", "The path is in the clipboard.");
        Notifier::show(ui, saved.with_subject("File", r"C:\records\2024-05-01_10-00-00.png"));
        (0..200).all(|step| {
            level.set(level_of_speech(step));
            thread::sleep(STEP);
            window_in_use() == before
        })
    });
    assert!(stayed, "another window has the keyboard now");
}

/// Right-click the icon. The wave goes on moving while the menu is open. Try every item: a chosen
/// microphone gets the check mark, and `Stop Whisper` ends the test. The icon comes back after a restart of
/// the Explorer.
#[test]
#[ignore = "needs a desktop"]
fn the_menu_is_used_by_hand() {
    let device = |name: &str, is_default| MicrophoneName { name: name.to_owned(), is_default };
    let mut menu = MicrophoneMenu {
        devices: vec![device("Microphone (HP 320 FHD Webcam)", true), device("Line & Phone", false)],
        listed_at: Some(Instant::now()),
        active: MicrophoneChoice::FromConfig,
        configured: Some("Line & Phone".to_owned()),
    };
    run_with(move |Application { ui, level, commands }| {
        RecordingIndicator::show(ui, RecordingMode::Command, None);
        ui.set_microphones(menu.clone());
        for step in 0.. {
            level.set(level_of_speech(step));
            match commands.recv_timeout(STEP) {
                Err(RecvTimeoutError::Timeout) => continue,
                Ok(TrayCommand::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(TrayCommand::ChooseMicrophone(choice)) => menu.active = choice,
                Ok(TrayCommand::Restart) => ui.balloon("Whisper", "Restarted.", BalloonKind::Info),
                Ok(TrayCommand::RefreshMicrophones) => {}
            }
            ui.set_microphones(menu.clone());
        }
    });
}
