//! The picture in the window: drawing on it, zoom and scrolling.

use std::time::Duration;

use eframe::egui::{Key, PointerButton, Pos2, vec2};
use tool_annotator::editor::Focus;
use tool_annotator::geometry::Area;

use crate::user::{CONTROL, PICTURE, Room, User, middle, on_picture, place};

/// Much larger than the usual window, which shows it with 24 %.
const LARGE_PICTURE: (u32, u32) = (3000, 2000);

/// Draws a rectangle of 100 x 100 points there.
fn draw_square(user: &mut User<'_>, corner: Pos2) {
    user.press(Key::R);
    user.drag(corner, corner + vec2(100.0, 100.0));
}

#[test]
fn a_large_picture_is_shown_as_a_whole_at_first() {
    let mut user = User::who_opens(LARGE_PICTURE, Room::default());
    assert_eq!(user.workspace().zoom.factor(), 0.24);
    assert!(user.sees("24 %") && user.sees("3000 \u{d7} 2000 px"));
    let corner = corner_of_large_picture(&user);
    user.click(middle(user.layout().panel.settings.snapping()));
    user.press(Key::R);
    user.drag(corner + vec2(120.0, 120.0), corner + vec2(240.0, 360.0));
    assert_eq!(user.item().area(), Area::new(500.0, 500.0, 500.0, 1000.0));
}

/// The picture has 720 x 480 points in the middle of the stage, on whole pixels of the screen.
fn corner_of_large_picture(user: &User<'_>) -> Pos2 {
    (middle(user.layout().stage) - vec2(360.0, 240.0)).round()
}

#[test]
fn corners_of_a_reduced_picture_can_be_grabbed() {
    let mut user = User::who_opens(LARGE_PICTURE, Room::default());
    let corner = corner_of_large_picture(&user);
    user.click(middle(user.layout().panel.settings.snapping()));
    user.press(Key::R);
    user.drag(corner + vec2(120.0, 120.0), corner + vec2(240.0, 240.0));
    let before = user.item().area();
    user.press(Key::S);
    // Five points beside it are 21 pixels of the picture.
    user.drag(corner + vec2(245.0, 245.0), corner + vec2(293.0, 293.0));
    assert_eq!(user.item().area().top_left(), before.top_left());
    assert_eq!(user.item().area().width, before.width + 200.0);
}

#[test]
fn pixels_of_the_screen_count_on_an_enlarged_screen() {
    let room = Room { pixels_per_point: 1.5, ..Room::default() };
    // The stage has 720 points for the picture, which are 1080 pixels.
    let mut user = User::who_opens(LARGE_PICTURE, room);
    assert_eq!(user.workspace().zoom.factor(), 0.36);
    user.look_at_the_corner();
    user.click(middle(user.layout().panel.settings.snapping()));
    draw_square(&mut user, on_picture(100.0, 100.0));
    assert_eq!(user.item().area(), Area::new(150.0, 150.0, 150.0, 150.0));
}

#[test]
fn everything_gets_smaller_in_a_small_window() {
    // A monitor with 1920 x 1080 pixels that shows everything twice as large, without the taskbar and the title.
    let room = Room { size: vec2(960.0, 453.0), pixels_per_point: 2.0 };
    let mut user = User::who_opens(PICTURE, room);
    let panel = user.layout().panel;
    user.click(middle(panel.settings.row(2).plus));
    user.click(middle(panel.settings.snapping()));
    let grid = user.editor().grid();
    assert_eq!((grid.size, grid.snapping), (25, false));
    assert!(user.sees("Cancel") && !user.has_closed_the_window());
    // And then it stands still.
    user.wait_a_second();
    assert!(user.next_frame_in() > Duration::from_secs(1), "{:?}", user.next_frame_in());
}

#[test]
fn a_small_picture_is_not_enlarged() {
    let user = User::who_opens((400, 300), Room::default());
    assert_eq!(user.workspace().zoom.factor(), 1.0);
    assert!(user.sees("100 %"));
}

#[test]
fn the_mouse_wheel_zooms_over_the_picture_only() {
    let mut user = User::who_never_saves();
    user.zoom_at(on_picture(500.0, 300.0), 1.0);
    assert_eq!(user.workspace().zoom.factor(), 1.12);
    user.zoom_at(middle(user.layout().panel.note_text), 1.0);
    assert_eq!(user.workspace().zoom.factor(), 1.12);
    user.zoom_at(on_picture(500.0, 300.0), -1.0);
    assert_eq!(user.workspace().zoom.factor(), 1.0);
}

#[test]
fn the_small_steps_of_a_touchpad_add_up() {
    let mut user = User::who_opens(LARGE_PICTURE, Room::default());
    let mut factor_after = |notches: f32| {
        for _ in 0..100 {
            user.zoom_at(on_picture(300.0, 300.0), notches / 100.0);
        }
        user.workspace().zoom.factor()
    };
    assert_eq!(factor_after(1.0), 0.269);
    assert_eq!(factor_after(-1.0), 0.24);
    // Nothing is left over from turning beyond the limit.
    assert_eq!(factor_after(-9.0), 0.2);
    assert_eq!(factor_after(1.0), 0.224);
}

#[test]
fn the_zoom_keeps_what_is_under_the_pointer() {
    let mut user = User::who_never_saves();
    let pointer = on_picture(500.0, 300.0);
    for _ in 0..4 {
        user.zoom_at(pointer, 1.0);
    }
    user.press(Key::L);
    user.drag(pointer, pointer + vec2(100.0, 0.0));
    let start = user.item().area().top_left();
    assert_eq!((start.x, start.y), (500.0, 300.0));
}

#[test]
fn the_picture_does_not_jump_when_it_gets_smaller() {
    let mut user = User::who_never_saves();
    for _ in 0..4 {
        user.zoom_at(on_picture(500.0, 300.0), 1.0);
    }
    // To the end on the right and at the bottom.
    user.pull(on_picture(500.0, 300.0), on_picture(-500.0, -700.0));
    user.press(Key::T);
    user.click(on_picture(500.0, 300.0));
    user.press(Key::Tab);
    user.zoom_at(on_picture(500.0, 300.0), -1.0);
    let place = user.place_of("Type...");
    assert!(place.is_some());
    user.wait();
    assert_eq!(user.place_of("Type..."), place);
}

#[test]
fn zooming_does_not_collect_letters() {
    let mut user = User::who_never_saves();
    user.press(Key::T);
    user.click(on_picture(300.0, 200.0));
    user.type_letters("abcdefghijklmnopqrstuvwxyz");
    // The bar shows the factor, and may need digits that it has not shown before.
    for _ in 0..12 {
        user.zoom_at(on_picture(500.0, 300.0), 1.0);
    }
    let before = user.rows_of_letters();
    for _ in 0..12 {
        user.zoom_at(on_picture(500.0, 300.0), -1.0);
    }
    assert_eq!(user.rows_of_letters(), before);
}

#[test]
fn the_middle_button_pulls_the_picture() {
    let mut user = User::who_never_saves();
    user.pull(on_picture(600.0, 400.0), on_picture(540.0, 360.0));
    draw_square(&mut user, on_picture(100.0, 100.0));
    assert_eq!(user.item().area(), Area::new(160.0, 140.0, 100.0, 100.0));
}

#[test]
fn the_wheel_does_not_scroll_while_it_is_held() {
    let mut user = User::who_never_saves();
    let (start, end) = (on_picture(600.0, 400.0), on_picture(540.0, 360.0));
    user.hold(PointerButton::Middle, start);
    user.move_to(end);
    user.scroll_at(end, -1.0);
    user.zoom_at(end, 1.0);
    user.let_go(PointerButton::Middle, end);
    draw_square(&mut user, on_picture(100.0, 100.0));
    assert_eq!(user.item().area(), Area::new(160.0, 140.0, 100.0, 100.0));
}

#[test]
fn the_middle_button_pulls_the_picture_by_a_text_too() {
    let mut user = User::who_never_saves();
    user.press(Key::T);
    user.click(on_picture(300.0, 200.0));
    user.press(Key::Tab);
    user.pull(on_picture(400.0, 250.0), on_picture(340.0, 210.0));
    assert_eq!(user.editor().focus(), Focus::Picture);
    draw_square(&mut user, on_picture(100.0, 100.0));
    assert_eq!(user.item().area(), Area::new(160.0, 140.0, 100.0, 100.0));
}

#[test]
fn keys_scroll_the_picture() {
    let mut user = User::who_never_saves();
    let mut corner_after = |key| {
        user.press(key);
        draw_square(&mut user, on_picture(100.0, 100.0));
        let area = user.item().area();
        user.press_with(CONTROL, Key::Z);
        (area.x, area.y)
    };
    assert_eq!(corner_after(Key::ArrowDown), (100.0, 140.0));
    assert_eq!(corner_after(Key::ArrowRight), (140.0, 140.0));
    assert_eq!(corner_after(Key::ArrowLeft), (100.0, 140.0));
    // The lowest part: 936 points with the margins, of which 673 can be seen. The grid rounds it.
    assert_eq!(corner_after(Key::End), (100.0, 360.0));
    assert_eq!(corner_after(Key::Home), (100.0, 100.0));
    assert_eq!(corner_after(Key::PageDown), (100.0, 360.0));
    assert_eq!(corner_after(Key::PageUp), (100.0, 100.0));
}

#[test]
fn an_item_beyond_the_edge_of_the_picture_can_be_moved() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(60.0, 400.0), on_picture(-14.0, 500.0));
    assert_eq!(user.item().area(), Area::new(-20.0, 400.0, 80.0, 100.0));
    user.press(Key::Escape);
    user.press(Key::S);
    user.drag(on_picture(-8.0, 440.0), on_picture(52.0, 440.0));
    assert_eq!(user.item().area(), Area::new(40.0, 400.0, 80.0, 100.0));
}

#[test]
fn a_corner_does_not_jump_to_the_pointer() {
    let mut user = User::who_never_saves();
    user.click(middle(user.layout().panel.settings.snapping()));
    draw_square(&mut user, on_picture(400.0, 300.0));
    user.press(Key::S);
    // The handle stands a little outside.
    user.drag(on_picture(504.0, 404.0), on_picture(507.0, 405.0));
    assert_eq!(user.item().area(), Area::new(400.0, 300.0, 103.0, 101.0));
}

#[test]
fn next_to_the_picture_nothing_can_be_drawn() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(-10.0, 400.0), on_picture(200.0, 500.0));
    assert!(user.editor().document().items.is_empty());
}

#[test]
fn a_drawing_ends_when_the_user_goes_to_another_window() {
    let mut user = User::who_never_saves();
    user.press(Key::L);
    user.hold(PointerButton::Primary, on_picture(300.0, 100.0));
    user.move_to(on_picture(400.0, 100.0));
    user.go_to_another_window();
    user.move_to(on_picture(500.0, 300.0));
    assert_eq!(user.item().area(), Area::new(300.0, 100.0, 100.0, 0.0));
}

#[test]
fn nothing_below_the_open_wheel_is_scrolled() {
    let mut user = User::who_never_saves();
    user.press(Key::Space);
    let on_wheel = place(user.wheel().button(3));
    user.scroll_at(on_wheel, -1.0);
    draw_square(&mut user, on_picture(500.0, 100.0));
    assert_eq!(user.item().area(), Area::new(500.0, 100.0, 100.0, 100.0));
    user.scroll_at(on_picture(500.0, 300.0), -1.0);
    draw_square(&mut user, on_picture(500.0, 100.0));
    assert_eq!(user.item().area(), Area::new(500.0, 200.0, 100.0, 100.0));
}
