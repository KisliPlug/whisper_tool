//! The round menu.

use eframe::egui::{Key, PointerButton, Pos2, pos2};
use tool_annotator::color::StrokeColor;
use tool_annotator::geometry::{Area, Point};
use tool_annotator::tool::Tool;
use tool_annotator::wheel::Section;

use crate::user::{CONTROL, User, middle, on_picture, place};

/// With the ring of tools open.
fn user_with_wheel() -> User<'static> {
    let mut user = User::who_never_saves();
    let dot = place(user.wheel().anchor);
    user.click(dot);
    assert_eq!(user.workspace().wheel.section(), Some(Section::Tools));
    user
}

/// The middle of a section of the menu.
fn section(user: &User<'_>, section: Section) -> Pos2 {
    let Point { x, y } = user.wheel().anchor;
    match section {
        Section::Tools => place(Point::new(x, y - 36.0)),
        Section::Colors => place(Point::new(x - 25.0, y + 25.0)),
        Section::Settings => place(Point::new(x + 25.0, y + 25.0)),
    }
}

fn button(user: &User<'_>, index: usize) -> Pos2 {
    place(user.wheel().button(index))
}

#[test]
fn the_wheel_offers_tools_and_colors() {
    let mut user = user_with_wheel();
    user.click(button(&user, 3));
    assert_eq!((user.editor().tool(), user.workspace().wheel.section()), (Tool::Arrow, None));

    user.press(Key::Space);
    user.click(section(&user, Section::Colors));
    user.click(button(&user, 5));
    let wheel = &user.workspace().wheel;
    assert_eq!((user.editor().style().color, wheel.section()), (StrokeColor::Blue, Some(Section::Colors)));
}

#[test]
fn every_button_of_the_mouse_picks_from_the_wheel() {
    for mouse_button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle] {
        let mut user = user_with_wheel();
        for (at, expected) in [
            (section(&user, Section::Colors), Some(Section::Colors)),
            (section(&user, Section::Tools), Some(Section::Tools)),
            (button(&user, 3), None),
        ] {
            user.hold(mouse_button, at);
            user.let_go(mouse_button, at);
            assert_eq!(user.workspace().wheel.section(), expected, "{mouse_button:?}");
        }
        assert_eq!(user.editor().tool(), Tool::Arrow, "{mouse_button:?}");
    }
}

#[test]
fn the_last_button_of_the_ring_removes_all_drawings_at_once() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    user.press(Key::Space);
    user.click(button(&user, 8));
    assert!(user.editor().document().items.is_empty());
    assert_eq!((user.editor().tool(), user.workspace().wheel.section()), (Tool::Rectangle, None));
    user.press_with(CONTROL, Key::Z);
    assert_eq!(user.item().area(), Area::new(500.0, 100.0, 100.0, 100.0));
}

#[test]
fn the_wheel_follows_its_dot() {
    let mut user = User::who_never_saves();
    let dot = place(user.wheel().anchor);
    user.drag(dot, pos2(500.0, 400.0));
    assert_eq!(user.wheel().anchor, Point::new(500.0, 400.0));
    assert_eq!(user.workspace().wheel.section(), None);
}

#[test]
fn the_wheel_stays_on_the_picture() {
    let mut user = User::who_never_saves();
    let stage = user.layout().stage;
    user.drag(place(user.wheel().anchor), middle(user.layout().panel.save));
    let expected = Point::new(stage.right() - 116.0, stage.bottom() - 116.0);
    assert_eq!(user.wheel().anchor, expected);
}

#[test]
fn the_settings_of_the_wheel_do_the_same_as_those_of_the_panel() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(500.0, 300.0), on_picture(600.0, 400.0));
    user.press(Key::Space);
    user.click(section(&user, Section::Settings));
    let settings = user.wheel().settings();
    let slider = settings.settings().row(0).slider;
    user.drag(middle(slider), pos2(slider.right() as f32 + 60.0, middle(slider).y));
    assert_eq!((user.editor().stroke_width(), user.item().style.width), (40, 40));
    user.click(middle(settings.settings().snapping()));
    assert!(!user.editor().grid().snapping);
    user.click(middle(settings.clear()));
    assert!(user.editor().document().items.is_empty());
    assert_eq!(user.workspace().wheel.section(), Some(Section::Settings));
}
