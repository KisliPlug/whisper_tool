//! The column with the tools, and the bar below the picture.

use eframe::egui::Key;
use tool_annotator::tool::Tool;
use tool_annotator::wheel::Section;

use crate::user::{Room, User, middle, on_picture};

#[test]
fn the_column_has_a_button_for_every_tool() {
    let mut user = User::who_never_saves();
    for (index, tool) in Tool::ALL.into_iter().enumerate().rev() {
        user.click(middle(user.layout().tools.ring_button(index)));
        assert_eq!(user.editor().tool(), tool);
    }
}

#[test]
fn the_buttons_below_the_tools_clear_the_picture_and_open_the_wheel() {
    let mut user = User::who_never_saves();
    let tools = user.layout().tools;
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    user.click(middle(tools.ring_button(Tool::ALL.len())));
    assert!(user.editor().document().items.is_empty());
    user.click(middle(tools.wheel()));
    assert_eq!(user.workspace().wheel.section(), Some(Section::Tools));
    user.click(middle(tools.wheel()));
    assert_eq!(user.workspace().wheel.section(), None);
}

#[test]
fn the_bar_below_the_picture_has_undo_and_redo() {
    let mut user = User::who_never_saves();
    let bar = user.layout().status_bar;
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    user.click(middle(bar.undo()));
    assert!(user.editor().document().items.is_empty());
    user.click(middle(bar.redo()));
    assert_eq!(user.editor().document().items.len(), 1);
}

#[test]
fn the_bar_below_the_picture_changes_the_zoom() {
    let mut user = User::who_opens((3000, 2000), Room::default());
    let bar = user.layout().status_bar;
    let factor_after = |user: &mut User<'_>, button| {
        user.click(middle(button));
        user.wait();
        user.workspace().zoom.factor()
    };
    assert_eq!(factor_after(&mut user, bar.zoom_in()), 0.288);
    assert_eq!(factor_after(&mut user, bar.zoom_out()), 0.24);
    assert_eq!(factor_after(&mut user, bar.zoom()), 1.0);
    assert!(!user.workspace().zoom.follows_window());
    assert_eq!(factor_after(&mut user, bar.fit()), 0.24);
    assert!(user.workspace().zoom.follows_window());
}

#[test]
fn a_button_explains_itself_after_a_while() {
    let mut user = User::who_never_saves();
    let arrow = middle(user.layout().tools.ring_button(3));
    user.move_to(arrow);
    assert!(!user.sees("Arrow \u{b7} A"));
    user.wait_a_second();
    assert!(user.sees("Arrow \u{b7} A"));
}
