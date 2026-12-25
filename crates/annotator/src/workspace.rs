//! Everything the window shows, and the commands that keys and buttons give.

use crate::editor::{Editor, Focus};
use crate::tool::Tool;
use crate::wheel::{RingButton, Wheel};
use crate::zoom::Zoom;

#[derive(Default)]
pub struct Workspace {
    pub editor: Editor,
    pub wheel: Wheel,
    pub zoom: Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    Delete,
    /// `Escape` outside of a text field.
    DropSelection,
    /// Closes the field for the name of a note.
    CloseField,
    ZoomIn,
    ZoomOut,
    /// The picture in its own size.
    ResetZoom,
    /// As much of the picture as the window can show.
    FitZoom,
    ToggleWheel,
    ChooseTool(Tool),
}

impl Workspace {
    pub fn run(&mut self, command: Command) {
        match command {
            Command::Undo => self.editor.undo(),
            Command::Redo => self.editor.redo(),
            Command::Copy => self.editor.copy(),
            Command::Cut => self.editor.cut(),
            Command::Paste => self.editor.paste(),
            Command::Delete => self.editor.delete(),
            Command::DropSelection => self.editor.drop_draft_and_selection(),
            Command::CloseField => self.editor.leave_field(),
            Command::ZoomIn => self.zoom = self.zoom.enlarged(Zoom::KEY_STEP),
            Command::ZoomOut => self.zoom = self.zoom.reduced(Zoom::KEY_STEP),
            Command::ResetZoom => self.zoom = Zoom::OWN_SIZE,
            Command::FitZoom => self.zoom = Zoom::FITTED,
            Command::ToggleWheel => self.wheel.toggle(self.editor.tool()),
            Command::ChooseTool(tool) => {
                self.editor.choose_tool(tool);
                self.wheel.show_tool(tool);
            }
        }
    }

    /// A button of the tool ring was released.
    pub fn press_ring(&mut self, button: RingButton) {
        match button {
            RingButton::Tool(tool) => self.editor.choose_tool(tool),
            RingButton::Clear => self.editor.clear_note(),
        }
        self.wheel.close();
    }

    /// Whether letters are typed instead of picking tools.
    pub fn is_typing(&self) -> bool {
        self.editor.focus() != Focus::Picture
    }
}
