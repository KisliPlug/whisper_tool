//! Keys that the recorded sessions do not have.

use eframe::egui::{Key, Modifiers};
use tool_annotator::editor::Focus;
use tool_annotator::export::SaveAs;
use tool_annotator::item::ItemId;
use tool_annotator::shortcuts::{Action, KeyPress, Movement, TextCommand, action};
use tool_annotator::tool::Tool;
use tool_annotator::workspace::Command;

const CONTROL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::CTRL };
/// `AltGr` on Windows.
const CONTROL_ALT: Modifiers = Modifiers { alt: true, ..Modifiers::CTRL };
const TEXT_FIELDS: [Focus; 3] = [Focus::NoteText, Focus::NoteName, Focus::Text(ItemId(1))];

fn press(modifiers: Modifiers, key: Key) -> KeyPress {
    KeyPress { key, place: Some(key), modifiers, repeated: false }
}

#[test]
fn text_fields_have_keys_for_the_clipboard() {
    let cases = [
        (Modifiers::CTRL, Key::C, TextCommand::Copy),
        (Modifiers::CTRL, Key::X, TextCommand::Cut),
        (Modifiers::CTRL, Key::V, TextCommand::Paste),
        (Modifiers::CTRL, Key::Insert, TextCommand::Copy),
        (Modifiers::SHIFT, Key::Delete, TextCommand::Cut),
        (Modifiers::SHIFT, Key::Insert, TextCommand::Paste),
    ];
    for (modifiers, key, command) in cases {
        let pressed = action(press(modifiers, key), Focus::NoteText);
        assert_eq!(pressed, Some(Action::Text(command)), "{modifiers:?} {key:?}");
    }
}

#[test]
fn everything_else_is_typed() {
    let keys = [
        press(Modifiers::NONE, Key::R),
        press(Modifiers::SHIFT, Key::R),
        press(CONTROL_ALT, Key::S),
        press(Modifiers::NONE, Key::Delete),
        press(Modifiers::NONE, Key::Space),
        press(Modifiers::CTRL, Key::Z),
        press(Modifiers::NONE, Key::Escape),
    ];
    for key in keys {
        assert_eq!(action(key, Focus::NoteText), None, "{key:?}");
    }
}

/// The toolkit would delete words and lines with them.
#[test]
fn some_keys_do_nothing_in_text_fields() {
    for key in [Key::H, Key::K, Key::U, Key::W] {
        for field in TEXT_FIELDS {
            assert_eq!(action(press(Modifiers::CTRL, key), field), Some(Action::Nothing), "{key:?}");
            assert_eq!(action(press(CONTROL_ALT, key), field), None, "{key:?}");
        }
    }
}

#[test]
fn text_fields_follow_the_layout() {
    // `Z` of a French keyboard is where `W` is on the others, and the other way round.
    let french = |key, place| KeyPress { place: Some(place), ..press(Modifiers::CTRL, key) };
    for field in TEXT_FIELDS {
        assert_eq!(action(french(Key::Z, Key::W), field), None, "the toolkit has to undo in {field:?}");
        assert_eq!(action(french(Key::W, Key::Z), field), Some(Action::Nothing), "{field:?}");
    }
}

#[test]
fn enter_and_escape_close_the_name_of_a_note() {
    for key in [Key::Enter, Key::Escape] {
        let closed = action(press(Modifiers::NONE, key), Focus::NoteName);
        assert_eq!(closed, Some(Action::Run(Command::CloseField)));
    }
}

#[test]
fn letters_are_looked_up_by_their_place() {
    // `Y` of a German keyboard is where `Z` is on the others.
    let swapped = KeyPress { key: Key::Y, place: Some(Key::Z), modifiers: Modifiers::CTRL, repeated: false };
    assert_eq!(action(swapped, Focus::Picture), Some(Action::Run(Command::Undo)));
    // A program that types for the user may not name a place.
    let without_place = KeyPress { place: None, ..press(Modifiers::NONE, Key::G) };
    let triangle = Action::Run(Command::ChooseTool(Tool::Triangle));
    assert_eq!(action(without_place, Focus::Picture), Some(triangle));
}

#[test]
fn a_key_that_is_held_down_saves_only_once() {
    let held = |key: KeyPress| action(KeyPress { repeated: true, ..key }, Focus::Picture);
    assert_eq!(held(press(Modifiers::CTRL, Key::S)), None);
    assert_eq!(held(press(CONTROL_SHIFT, Key::S)), None);
    assert_eq!(held(press(Modifiers::NONE, Key::Space)), None);
    assert_eq!(held(press(Modifiers::CTRL, Key::Z)), Some(Action::Run(Command::Undo)));

    let first = action(press(CONTROL_SHIFT, Key::S), Focus::Text(ItemId(1)));
    assert_eq!(first, Some(Action::Save(SaveAs::PicturesOnClipboard)));
}

#[test]
fn what_is_selected_is_deleted_whatever_else_is_held_down() {
    let modifiers = [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL, Modifiers::ALT, CONTROL_ALT];
    for (modifiers, key) in
        modifiers.into_iter().flat_map(|held| [(held, Key::Delete), (held, Key::Backspace)])
    {
        let pressed = action(press(modifiers, key), Focus::Picture);
        assert_eq!(pressed, Some(Action::Run(Command::Delete)), "{modifiers:?} {key:?}");
    }
}

#[test]
fn arrows_and_their_neighbours_move_something() {
    let cases = [
        (Key::ArrowLeft, Movement::Left),
        (Key::ArrowRight, Movement::Right),
        (Key::ArrowUp, Movement::Up),
        (Key::ArrowDown, Movement::Down),
        (Key::PageUp, Movement::PageUp),
        (Key::PageDown, Movement::PageDown),
        (Key::Home, Movement::Start),
        (Key::End, Movement::End),
    ];
    for (key, movement) in cases {
        let pressed = press(Modifiers::NONE, key);
        assert_eq!(action(pressed, Focus::Picture), Some(Action::Move(movement)), "{key:?}");
        let held = KeyPress { repeated: true, ..pressed };
        assert_eq!(action(held, Focus::Picture), Some(Action::Move(movement)), "{key:?}");
        assert_eq!(action(pressed, Focus::NoteName), None, "{key:?}");
    }
}

#[test]
fn page_keys_belong_to_texts_with_several_lines() {
    for field in [Focus::NoteText, Focus::Text(ItemId(1))] {
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            let pressed = |key| action(press(modifiers, key), field);
            assert_eq!(pressed(Key::PageUp), Some(Action::Text(TextCommand::PageUp)), "{field:?}");
            assert_eq!(pressed(Key::PageDown), Some(Action::Text(TextCommand::PageDown)), "{field:?}");
        }
    }
}
