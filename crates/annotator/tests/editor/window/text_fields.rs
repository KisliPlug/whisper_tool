//! Typing: into texts of the picture, and into the name and the text of a note.

use std::time::Duration;

use eframe::egui::{Key, PointerButton, Rect, vec2};
use tool_annotator::editor::Focus;
use tool_annotator::geometry::Area;
use tool_annotator::tool::Tool;

use crate::user::{CONTROL, User, middle, on_picture};

/// With an empty text at (300, 200), which has the focus.
fn user_with_text() -> User<'static> {
    let mut user = User::who_never_saves();
    user.press(Key::T);
    user.click(on_picture(300.0, 200.0));
    user
}

#[test]
fn a_click_with_the_text_tool_starts_typing() {
    let mut user = user_with_text();
    assert!(user.sees("Type..."));
    user.type_letters("row");
    assert_eq!((user.text(), user.editor().tool()), ("row", Tool::Select));
    assert!(!user.sees("Type..."));

    user.press(Key::Tab);
    user.type_letters("r");
    assert_eq!((user.text(), user.editor().tool()), ("row", Tool::Rectangle));
}

#[test]
fn a_press_next_to_a_text_field_ends_typing() {
    for button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle] {
        let mut user = User::who_never_saves();
        user.click(middle(user.layout().panel.note_text));
        user.type_letters("top");
        user.hold(button, on_picture(400.0, 300.0));
        user.let_go(button, on_picture(400.0, 300.0));
        user.type_letters("a");
        let note = user.editor().document().active_note();
        assert_eq!((note.text.as_str(), user.editor().tool()), ("top", Tool::Arrow), "{button:?}");
    }
}

/// The keyboard of a console has these.
#[test]
fn keys_that_would_delete_words_do_nothing() {
    let mut user = user_with_text();
    user.type_letters("row");
    for key in [Key::H, Key::K, Key::U, Key::W] {
        user.press_with(CONTROL, key);
        assert_eq!(user.text(), "row", "{key:?}");
    }
}

/// The font for emojis is not the same everywhere.
#[cfg(windows)]
#[test]
fn an_emoji_is_removed_as_a_whole() {
    let mut user = user_with_text();
    user.receive_clipboard("\u{26A0}\u{FE0F} Внимание\nИсправить");
    // Between the sign and the invisible mark that belongs to it.
    user.click(on_picture(320.0, 212.0));
    user.press(Key::Backspace);
    assert_eq!(user.text(), " Внимание\nИсправить");
}

/// It belongs to the sign before it. Without one it would be drawn as a circle of dots.
#[test]
fn a_mark_without_a_sign_is_not_kept() {
    const PASTED: &str = "\u{FE0F}ab\n\u{20E3}c\u{FE0F}";
    const KEPT: &str = "ab\nc\u{FE0F}";
    let mut user = user_with_text();
    user.receive_clipboard(PASTED);
    assert_eq!(user.text(), KEPT);

    user.click(middle(user.layout().panel.note_text));
    user.receive_clipboard(PASTED);
    assert_eq!(user.editor().document().active_note().text, KEPT);
    user.click(middle(user.layout().panel.notes));
    user.press_with(CONTROL, Key::A);
    user.receive_clipboard("\u{FE0F}Door");
    assert_eq!(user.editor().document().active_note().name.as_deref(), Some("Door"));
}

#[test]
fn text_fields_use_the_clipboard_of_the_system() {
    let mut user = user_with_text();
    user.type_letters("row");
    user.press_with(CONTROL, Key::C);
    assert_eq!(user.copied(), None, "nothing was marked");
    user.press_with(CONTROL, Key::A);
    user.press_with(CONTROL, Key::X);
    assert_eq!((user.copied(), user.text()), (Some("row"), ""));
    user.press_with(CONTROL, Key::V);
    assert!(user.has_asked_for_the_clipboard());
    user.receive_clipboard("two\nlines");
    assert_eq!(user.text(), "two\nlines");
}

#[test]
fn a_page_in_a_text_field_is_what_it_shows() {
    let lines: Vec<_> = (0..40).map(|number| format!("line {number}")).collect();
    let mut user = User::who_never_saves();
    user.click(middle(user.layout().panel.note_text));
    user.receive_clipboard(&lines.join("\n"));
    // The caret is at the end.
    user.press(Key::PageUp);
    let after_one_page = line_of_next_letter(&mut user);
    assert!((25..36).contains(&after_one_page), "{after_one_page}");
    user.press(Key::PageUp);
    let after_two_pages = line_of_next_letter(&mut user);
    assert_eq!(39 - after_one_page, after_one_page - after_two_pages);
    user.press(Key::PageDown);
    assert_eq!(line_of_next_letter(&mut user), after_one_page);
}

/// Types a letter into the text of the note, and removes it again.
fn line_of_next_letter(user: &mut User<'_>) -> usize {
    user.type_letters("z");
    let text = &user.editor().document().active_note().text;
    let line = text.lines().position(|line| line.contains('z')).expect("the letter was typed");
    user.press(Key::Backspace);
    line
}

#[test]
fn a_page_in_a_text_of_the_picture_is_what_it_shows() {
    let mut user = user_with_text();
    user.receive_clipboard("a\nb\nc\nd\ne\nf\ng\nh");
    // The box has grown with its text, so all lines can be seen.
    user.press(Key::PageUp);
    user.type_letters("z");
    assert!(user.text().starts_with("az\nb") || user.text().starts_with("za\nb"), "{}", user.text());
}

#[test]
fn the_hint_stays_inside_of_a_small_box() {
    let mut user = User::who_never_saves();
    user.press(Key::T);
    user.hold(PointerButton::Primary, on_picture(300.0, 200.0));
    user.move_to(on_picture(340.0, 240.0));
    // While the box is being drawn, and afterwards.
    let drawn = Rect::from_min_size(on_picture(300.0, 200.0), vec2(40.0, 40.0));
    let hint = user.place_of("Type...").expect("an empty text has a hint");
    assert!(drawn.contains_rect(hint), "{hint}");
    user.let_go(PointerButton::Primary, on_picture(340.0, 240.0));
    assert_eq!(user.item().area(), Area::new(300.0, 200.0, 40.0, 40.0));
    let hint = user.place_of("Type...").expect("an empty text has a hint");
    assert!(drawn.contains_rect(hint), "{hint}");
}

#[test]
fn a_line_across_a_text_takes_the_press() {
    let mut user = user_with_text();
    user.press(Key::Tab);
    user.press(Key::L);
    user.drag(on_picture(260.0, 240.0), on_picture(620.0, 240.0));
    user.press(Key::Escape);
    user.press(Key::S);
    user.drag(on_picture(400.0, 240.0), on_picture(400.0, 280.0));
    assert_eq!(user.editor().focus(), Focus::Picture);
    assert_eq!(user.item().area(), Area::new(260.0, 280.0, 360.0, 0.0));
    // Next to the line the text takes it.
    user.click(on_picture(400.0, 220.0));
    assert!(matches!(user.editor().focus(), Focus::Text(_)));
}

#[test]
fn a_text_below_the_status_bar_takes_no_presses() {
    let mut user = User::who_never_saves();
    user.press(Key::T);
    // It reaches further down than the picture can be seen.
    user.click(on_picture(300.0, 620.0));
    let bar = user.layout().status_bar.whole;
    let on_bar = middle(bar);
    assert!(user.editor().focus() != Focus::Picture && on_bar.x > on_picture(300.0, 0.0).x);
    user.click(on_bar);
    assert_eq!(user.editor().focus(), Focus::Picture);
}

#[test]
fn an_idle_window_rests() {
    let mut user = user_with_text();
    for _ in 0..200 {
        user.wait();
    }
    assert!(user.next_frame_in() > Duration::ZERO, "only the caret blinks");
    user.press(Key::Tab);
    for _ in 0..200 {
        user.wait();
    }
    assert!(user.next_frame_in() > Duration::from_secs(60), "{:?}", user.next_frame_in());
}
