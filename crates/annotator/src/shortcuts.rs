//! What the keys mean.

use eframe::egui::{Key, Modifiers};

use crate::editor::Focus;
use crate::export::SaveAs;
use crate::tool::Tool;
use crate::workspace::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Run(Command),
    Save(SaveAs),
    /// For the text field that has the focus.
    Text(TextCommand),
    /// For the slider that was used last, or for the view of the picture.
    Move(Movement),
    /// Nobody gets the key. A text field would delete words or lines with it.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCommand {
    Copy,
    Cut,
    Paste,
    /// The caret goes up by as many lines as the field shows.
    PageUp,
    PageDown,
}

/// The arrow keys and those next to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Start,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct KeyPress {
    /// What the layout of the keyboard makes of the key.
    pub key: Key,
    /// The place of the key, named after the US layout. Letters are looked up by it first, so that they are at
    /// the same place on every keyboard. Only text fields follow the layout.
    pub place: Option<Key>,
    pub modifiers: Modifiers,
    /// The key is being held down.
    pub repeated: bool,
}

/// `None` leaves the key to the text field, or to nobody.
pub fn action(press: KeyPress, focus: Focus) -> Option<Action> {
    let Modifiers { ctrl, alt, shift, .. } = press.modifiers;
    // Whatever else is held down.
    if focus == Focus::Picture && matches!(press.key, Key::Delete | Key::Backspace) {
        return Some(Action::Run(Command::Delete));
    }
    // `AltGr` arrives as `Ctrl` with `Alt`, and types characters.
    if ctrl && !alt {
        return with_control(press).or_else(|| match focus {
            Focus::Picture => on_picture_with_control(press),
            _ => in_field_with_control(press.key),
        });
    }
    match focus {
        Focus::Picture if !alt => on_picture(press),
        Focus::NoteName if matches!(press.key, Key::Enter | Key::Escape) => {
            Some(Action::Run(Command::CloseField))
        }
        Focus::NoteText | Focus::Text(_) if matches!(press.key, Key::PageUp | Key::PageDown) => {
            let is_up = press.key == Key::PageUp;
            Some(Action::Text(if is_up { TextCommand::PageUp } else { TextCommand::PageDown }))
        }
        _ if shift && !alt => in_field_with_shift(press.key),
        _ => None,
    }
}

fn with_control(press: KeyPress) -> Option<Action> {
    let action = match press.letter_or_key() {
        Key::S if press.repeated => return None,
        Key::S if press.modifiers.shift => Action::Save(SaveAs::PicturesOnClipboard),
        Key::S => Action::Save(SaveAs::Project),
        Key::Plus | Key::Equals => Action::Run(Command::ZoomIn),
        Key::Minus => Action::Run(Command::ZoomOut),
        Key::Num0 => Action::Run(Command::ResetZoom),
        _ => return None,
    };
    Some(action)
}

fn on_picture_with_control(press: KeyPress) -> Option<Action> {
    let command = match press.letter_or_key() {
        Key::Z => Command::Undo,
        Key::Y => Command::Redo,
        Key::C => Command::Copy,
        Key::X => Command::Cut,
        Key::V => Command::Paste,
        _ => return None,
    };
    Some(Action::Run(command))
}

/// The toolkit has keys of its own for text fields, for example to undo. It looks at the letter and not at its place.
fn in_field_with_control(key: Key) -> Option<Action> {
    let command = match key {
        Key::C | Key::Insert => TextCommand::Copy,
        Key::X => TextCommand::Cut,
        Key::V => TextCommand::Paste,
        Key::H | Key::K | Key::U | Key::W => return Some(Action::Nothing),
        _ => return None,
    };
    Some(Action::Text(command))
}

fn in_field_with_shift(key: Key) -> Option<Action> {
    let command = match key {
        Key::Delete => TextCommand::Cut,
        Key::Insert => TextCommand::Paste,
        _ => return None,
    };
    Some(Action::Text(command))
}

fn on_picture(press: KeyPress) -> Option<Action> {
    if let Some(movement) = movement(press.key) {
        return Some(Action::Move(movement));
    }
    let command = match press.key {
        Key::Escape => Command::DropSelection,
        // A key that is held down would open and close the wheel all the time.
        _ if press.repeated => return None,
        Key::Space => Command::ToggleWheel,
        _ => Command::ChooseTool(press.tool()?),
    };
    Some(Action::Run(command))
}

fn movement(key: Key) -> Option<Movement> {
    let movement = match key {
        Key::ArrowLeft => Movement::Left,
        Key::ArrowRight => Movement::Right,
        Key::ArrowUp => Movement::Up,
        Key::ArrowDown => Movement::Down,
        Key::PageUp => Movement::PageUp,
        Key::PageDown => Movement::PageDown,
        Key::Home => Movement::Start,
        Key::End => Movement::End,
        _ => return None,
    };
    Some(movement)
}

impl KeyPress {
    fn letter_or_key(self) -> Key {
        self.place.filter(|place| letter(*place).is_some()).unwrap_or(self.key)
    }

    fn tool(self) -> Option<Tool> {
        let by_key = |key| letter(key).and_then(Tool::by_letter);
        self.place.and_then(by_key).or_else(|| by_key(self.key))
    }
}

fn letter(key: Key) -> Option<char> {
    let mut characters = key.name().chars();
    let first = characters.next().filter(char::is_ascii_uppercase)?;
    characters.next().is_none().then_some(first)
}
