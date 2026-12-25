//! Notes, colors and sliders.

use eframe::egui::{Key, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use tool_annotator::color::StrokeColor;
use tool_annotator::editor::Focus;
use tool_annotator::geometry::Area;
use tool_annotator::item::NoteId;
use tool_annotator::tool::Tool;
use tool_annotator::window::layout::PanelLayout;

use crate::user::{CONTROL, User, middle, on_picture};

/// The middle of the row, as long as the list is not scrolled.
fn row(user: &User<'_>, index: usize) -> Pos2 {
    let notes = user.layout().panel.notes;
    let first = notes.part((0.0, 0.0), (notes.width, PanelLayout::NOTE_HEIGHT));
    middle(first) + vec2(0.0, index as f32 * PanelLayout::NOTE_STEP as f32)
}

fn add_note(user: &mut User<'_>) {
    user.click(middle(user.layout().panel.new_note));
}

fn active_name(user: &User<'_>) -> String {
    user.editor().document().active_note().display_name()
}

#[test]
fn a_new_note_can_be_named_at_once() {
    let mut user = User::who_never_saves();
    add_note(&mut user);
    user.type_letters("b");
    user.press(Key::Enter);
    user.type_letters("p");
    assert_eq!((active_name(&user).as_str(), user.editor().tool()), ("Note 2b", Tool::Pen));
}

#[test]
fn a_click_shows_a_note_and_another_one_renames_it() {
    let mut user = User::who_never_saves();
    add_note(&mut user);
    user.press(Key::Enter);
    user.click(row(&user, 0));
    assert_eq!(user.editor().document().active_note().id, NoteId(1));
    assert_eq!(user.editor().focus(), Focus::Picture);
    user.click(row(&user, 0));
    assert_eq!(user.editor().focus(), Focus::NoteName);
    user.press_with(CONTROL, Key::A);
    user.type_letters("door");
    user.press(Key::Escape);
    assert_eq!(active_name(&user), "door");
}

#[test]
fn a_new_note_knows_nothing_of_a_removed_one() {
    let mut user = User::who_never_saves();
    add_note(&mut user);
    user.click(middle(user.layout().panel.note_text));
    user.type_letters("row");
    // A field remembers what can be undone only after a pause.
    user.wait_a_second();
    user.press(Key::Tab);
    user.press_with(CONTROL, Key::Z);
    assert_eq!(user.editor().document().notes().len(), 1);

    add_note(&mut user);
    user.click(middle(user.layout().panel.note_text));
    user.press_with(CONTROL, Key::Z);
    assert_eq!(user.editor().focus(), Focus::NoteText);
    assert_eq!(user.editor().document().active_note().text, "");
}

#[test]
fn the_list_shows_the_active_note() {
    let mut user = User::who_never_saves();
    for _ in 0..20 {
        add_note(&mut user);
        user.press(Key::Enter);
    }
    user.wait();
    assert!(user.sees("Note 21") && !user.sees("Note 3"));
    let list = user.layout().panel.notes;
    let shown = user.place_of("Note 21").expect("it was seen");
    let place = Rect::from_min_size(
        pos2(list.x as f32, list.y as f32),
        Vec2::new(list.width as f32, list.height as f32),
    );
    assert!(place.contains_rect(shown), "{shown} in {place}");
    // Further up are the older ones.
    user.scroll_at(row(&user, 0), 20.0);
    user.click(row(&user, 0));
    assert_eq!(user.editor().document().active_note().id, NoteId(1));
}

#[test]
fn a_long_name_is_cut_at_the_end_of_its_row() {
    const NAME: &str = "a name that is much longer than any row of the list could ever be";
    let mut user = User::who_never_saves();
    user.click(row(&user, 0));
    user.press_with(CONTROL, Key::A);
    user.receive_clipboard(NAME);
    user.press(Key::Enter);
    user.wait();
    let shown = user.place_of(NAME).expect("a part of the name can be seen");
    let right = user.layout().panel.notes.right() as f32;
    // The pen stands behind it.
    assert!(shown.right() < right - 20.0, "{shown}");
    assert_eq!(active_name(&user), NAME);
}

#[test]
fn a_color_of_the_panel_changes_what_is_selected() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    user.click(middle(user.layout().panel.color(3)));
    assert_eq!(user.editor().style().color, StrokeColor::Green);
    assert_eq!(user.item().style.color, StrokeColor::Green);
}

/// The middle of the slider for the width of strokes, and a place beyond its right end.
fn slider(user: &User<'_>) -> (Pos2, Pos2) {
    let slider = user.layout().panel.settings.row(0).slider;
    (middle(slider), pos2(slider.right() as f32 + 60.0, middle(slider).y))
}

#[test]
fn only_the_main_button_moves_a_slider() {
    let mut user = User::who_never_saves();
    let (start, end) = slider(&user);
    let mut width_after = |button| {
        user.hold(button, start);
        user.move_to(end);
        user.let_go(button, end);
        user.editor().stroke_width()
    };
    assert_eq!(width_after(PointerButton::Secondary), 4);
    assert_eq!(width_after(PointerButton::Middle), 4);
    assert_eq!(width_after(PointerButton::Primary), 40);
}

#[test]
fn a_slider_does_not_follow_the_pointer_from_another_window() {
    let mut user = User::who_never_saves();
    let (start, end) = slider(&user);
    user.hold(PointerButton::Primary, start);
    let width = user.editor().stroke_width();
    // The button is released there, and nobody tells this window.
    user.go_to_another_window();
    user.move_to(end);
    assert_eq!(user.editor().stroke_width(), width);
}

#[test]
fn pulling_a_slider_is_one_undo_step() {
    let mut user = User::who_never_saves();
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    let (start, end) = slider(&user);
    user.drag(start, end);
    assert_eq!(user.item().style.width, 40);
    assert_eq!(user.editor().history().undo_steps(), 2);
    user.press_with(CONTROL, Key::Z);
    assert_eq!(user.item().style.width, 4);
}

#[test]
fn keys_move_the_slider_that_was_used_last() {
    let mut user = User::who_never_saves();
    let (start, end) = slider(&user);
    user.drag(start, end);
    let mut width_after = |key| {
        user.press(key);
        user.editor().stroke_width()
    };
    assert_eq!(width_after(Key::ArrowLeft), 39);
    assert_eq!(width_after(Key::PageDown), 35);
    assert_eq!(width_after(Key::Home), 1);
    assert_eq!(width_after(Key::ArrowUp), 2);
    // Any press of the mouse gives the keys back to the picture.
    user.click(on_picture(500.0, 400.0));
    user.press(Key::End);
    assert_eq!(user.editor().stroke_width(), 2);
    user.press(Key::R);
    user.drag(on_picture(500.0, 100.0), on_picture(600.0, 200.0));
    assert_eq!(user.item().area(), Area::new(500.0, 360.0, 100.0, 100.0));
}

#[test]
fn a_slider_has_buttons_for_single_steps() {
    let mut user = User::who_never_saves();
    let row = user.layout().panel.settings.row(1);
    user.click(middle(row.plus));
    user.click(middle(row.plus));
    user.click(middle(row.minus));
    assert_eq!(user.editor().font_size(), 22);
    user.click(middle(user.layout().panel.settings.snapping()));
    assert!(!user.editor().grid().snapping);
}
