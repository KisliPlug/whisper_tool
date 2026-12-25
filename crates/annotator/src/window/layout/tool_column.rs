//! The column with the tools.

use crate::geometry::Area;
use crate::tool::Tool;

#[derive(Clone, Copy, Debug)]
pub struct ToolColumnLayout {
    pub whole: Area,
}

impl ToolColumnLayout {
    pub const WIDTH: f64 = 56.0;
    const BUTTON: f64 = 40.0;
    const STEP: f64 = 44.0;
    const MARGIN: f64 = 8.0;
    /// Additional room for the line below the tools.
    const DIVIDER_ROOM: f64 = 13.0;

    /// In the order of the ring of the wheel. The button that removes all drawings is the last one.
    pub fn ring_button(self, index: usize) -> Area {
        self.button(index)
    }

    /// Opens the wheel.
    pub fn wheel(self) -> Area {
        self.button(Tool::ALL.len() + 1)
    }

    /// Between the tools and the other buttons.
    pub fn divider(self) -> Area {
        let above = self.ring_button(Tool::ALL.len() - 1).bottom();
        let below = self.ring_button(Tool::ALL.len()).y;
        let y = (above + below - 1.0) / 2.0;
        self.whole.part((14.0, y - self.whole.y), (Self::WIDTH - 28.0, 1.0))
    }

    fn button(self, index: usize) -> Area {
        let room = if index < Tool::ALL.len() { 0.0 } else { Self::DIVIDER_ROOM };
        let y = Self::MARGIN + index as f64 * Self::STEP + room;
        self.whole.part((Self::MARGIN, y), (Self::BUTTON, Self::BUTTON))
    }
}
