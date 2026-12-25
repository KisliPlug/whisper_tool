//! The round menu with tools, colors and settings.

use crate::geometry::{Area, Point};
use crate::tool::Tool;

/// Between the middle of the wheel and the edges of the part of the window where it may be. An open wheel has room.
const MARGIN: f64 = 116.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Tools,
    Colors,
    Settings,
}

pub const CLEAR_DRAWINGS: &str = "Clear drawings";

/// A button of the tool ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingButton {
    Tool(Tool),
    /// Removes all drawings of the active note.
    Clear,
}

impl RingButton {
    /// Clockwise from the top.
    pub fn all() -> impl Iterator<Item = Self> {
        Tool::ALL.into_iter().map(Self::Tool).chain([Self::Clear])
    }

    /// What it does, and the key that does the same.
    pub fn hint(self) -> String {
        match self {
            Self::Tool(tool) => format!("{} \u{b7} {}", tool.label(), tool.letter()),
            Self::Clear => CLEAR_DRAWINGS.to_owned(),
        }
    }
}

#[derive(Debug)]
pub struct Wheel {
    /// The middle, in points of the window.
    anchor: Point,
    open: Option<Section>,
    highlighted: RingButton,
}

impl Default for Wheel {
    fn default() -> Self {
        Self { anchor: Point::new(136.0, 196.0), open: None, highlighted: RingButton::Tool(Tool::Select) }
    }
}

impl Wheel {
    /// `None` while the wheel is closed.
    pub fn section(&self) -> Option<Section> {
        self.open
    }

    /// The button that was last under the pointer. It stays marked when the pointer leaves the ring.
    pub fn highlighted(&self) -> RingButton {
        self.highlighted
    }

    pub fn highlight(&mut self, button: RingButton) {
        self.highlighted = button;
    }

    /// The middle, moved into this part of the window if it has become smaller.
    pub fn anchor(&self, stage: Area) -> Point {
        let inside = |value: f64, start: f64, end: f64| value.min(end - MARGIN).max(start + MARGIN);
        Point::new(
            inside(self.anchor.x, stage.x, stage.right()),
            inside(self.anchor.y, stage.y, stage.bottom()),
        )
    }

    pub fn drag_to(&mut self, position: Point, stage: Area) {
        self.anchor = position;
        self.anchor = self.anchor(stage);
    }

    /// Opens with the ring of tools.
    pub fn toggle(&mut self, current: Tool) {
        if self.open.is_some() {
            self.close();
        } else {
            self.open = Some(Section::Tools);
            self.highlighted = RingButton::Tool(current);
        }
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// A press on one of the three parts in the middle. `Settings` closes the wheel when it is shown already.
    pub fn choose_section(&mut self, section: Section) {
        let again = section == Section::Settings && self.open == Some(section);
        self.open = (!again).then_some(section);
    }

    /// The tool was chosen with its key: an open wheel shows it.
    pub fn show_tool(&mut self, tool: Tool) {
        if self.open.is_some() {
            self.open = Some(Section::Tools);
            self.highlighted = RingButton::Tool(tool);
        }
    }
}
