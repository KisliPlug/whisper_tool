//! Saving, giving up, and the end of the window.

use std::mem;

use eframe::egui::{Key, PointerButton, vec2};
use serde_json::{Value, json};
use tool_annotator::geometry::Area;
use tool_annotator::window::layout::PanelLayout;
use tool_core::screen::{Delivery, EditorOutcome};

use crate::user::{CONTROL, CONTROL_SHIFT, User, middle, on_picture};

#[test]
fn a_drawing_is_saved_and_the_window_closes() {
    let saved = saved_after(|user| {
        user.press(Key::R);
        user.drag(on_picture(100.0, 100.0), on_picture(200.0, 180.0));
        assert!(!user.has_closed_the_window());
        user.press_with(CONTROL, Key::S);
        assert!(user.has_closed_the_window());
    });
    let item = &annotations(&saved)["notes"][0]["items"][0];
    assert_eq!((&item["type"], &item["bbox"]), (&json!("rectangle"), &json!([100, 100, 200, 180])));
}

#[test]
fn every_button_for_saving_does_its_part() {
    assert!(matches!(saved_with(|panel| panel.save).as_slice(), [EditorOutcome::Project { .. }]));
    let files = saved_with(|panel| panel.save_to_clipboard);
    assert!(matches!(files.as_slice(), [EditorOutcome::Pictures { delivery: Delivery::Files, .. }]));
    let path = saved_with(|panel| panel.save_pictures);
    assert!(matches!(path.as_slice(), [EditorOutcome::Pictures { delivery: Delivery::PathOfFirst, .. }]));
    assert!(saved_with(|panel| panel.cancel).is_empty());
}

/// Everything that is saved when the user clicks this button. The window closes each time.
fn saved_with(button: fn(PanelLayout) -> Area) -> Vec<EditorOutcome> {
    saved_after(|user| {
        user.click(middle(button(user.layout().panel)));
        assert!(user.has_closed_the_window());
    })
}

/// Everything that is saved while the user does this.
fn saved_after(action: impl FnOnce(&mut User<'_>)) -> Vec<EditorOutcome> {
    let mut saved = Vec::new();
    let mut user = User::new(Box::new(|outcome| {
        saved.push(outcome.clone());
        Ok(())
    }));
    action(&mut user);
    drop(user);
    saved
}

fn annotations(saved: &[EditorOutcome]) -> Value {
    let [EditorOutcome::Project { annotations, .. }] = saved else { panic!("not one project") };
    serde_json::from_slice(annotations).expect("annotations are JSON")
}

#[test]
fn nothing_more_is_saved_while_the_window_closes() {
    let saved = saved_after(|user| {
        let save = middle(user.layout().panel.save);
        user.click(save);
        user.click(save);
        user.press_with(CONTROL_SHIFT, Key::S);
    });
    assert!(matches!(saved.as_slice(), [EditorOutcome::Project { .. }]));
}

#[test]
fn a_slow_or_unsteady_click_is_a_click_too() {
    let unsteady = saved_after(|user| {
        let save = middle(user.layout().panel.save);
        user.drag(save - vec2(9.0, 0.0), save + vec2(9.0, 0.0));
    });
    assert_eq!(unsteady.len(), 1);
    let slow = saved_after(|user| {
        let save = middle(user.layout().panel.save);
        user.hold(PointerButton::Primary, save);
        user.wait_a_second();
        user.let_go(PointerButton::Primary, save);
    });
    assert_eq!(slow.len(), 1);
    // The user has changed their mind.
    let elsewhere = saved_after(|user| {
        user.drag(middle(user.layout().panel.save), on_picture(400.0, 300.0));
    });
    assert!(elsewhere.is_empty());
}

#[test]
fn the_window_stays_open_until_saving_works() {
    let mut disk_is_full = true;
    let mut user = User::new(Box::new(|_| {
        if mem::take(&mut disk_is_full) { Err("the disk is full".to_owned()) } else { Ok(()) }
    }));
    user.press_with(CONTROL, Key::S);
    user.wait();
    assert!(user.sees("Nothing was saved: the disk is full"));
    assert!(!user.has_closed_the_window());
    user.press_with(CONTROL, Key::S);
    assert!(user.has_closed_the_window());
}

#[test]
fn an_emptied_name_is_not_saved() {
    let saved = saved_after(|user| {
        user.press(Key::R);
        user.drag(on_picture(100.0, 100.0), on_picture(200.0, 180.0));
        user.click(middle(user.layout().panel.notes));
        user.press_with(CONTROL, Key::A);
        user.press(Key::Backspace);
        user.press_with(CONTROL, Key::S);
    });
    assert_eq!(annotations(&saved)["notes"][0]["name"], json!("Note 1"));
}
