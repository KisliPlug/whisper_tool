//! Where everything is, in points of the window.
//!
//! The tools stand on the left and the panel on the right. The picture has the room between them, above a bar
//! with its zoom.

mod panel;
mod settings;
mod stage;
mod status_bar;
mod tool_column;
mod wheel;

use crate::geometry::Area;
use crate::wheel::Wheel;

pub use panel::PanelLayout;
pub use settings::{SettingRow, SettingsLayout};
pub use stage::{PICTURE_MARGIN, SCROLL_BAR, StageLayout};
pub use status_bar::StatusBarLayout;
pub use tool_column::ToolColumnLayout;
pub use wheel::{WheelLayout, WheelPart, WheelSettingsLayout};

#[derive(Clone, Copy, Debug)]
pub struct WindowLayout {
    pub whole: Area,
    pub tools: ToolColumnLayout,
    /// For the picture.
    pub stage: Area,
    pub status_bar: StatusBarLayout,
    pub panel: PanelLayout,
}

impl WindowLayout {
    pub fn new(window: Area, notes: usize) -> Self {
        let left = ToolColumnLayout::WIDTH;
        let width = window.width - left - PanelLayout::WIDTH;
        let height = window.height - StatusBarLayout::HEIGHT;
        let panel = window.part((left + width, 0.0), (PanelLayout::WIDTH, window.height));
        Self {
            whole: window,
            tools: ToolColumnLayout { whole: window.part((0.0, 0.0), (left, window.height)) },
            stage: window.part((left, 0.0), (width, height)),
            status_bar: StatusBarLayout {
                whole: window.part((left, height), (width, StatusBarLayout::HEIGHT)),
            },
            panel: PanelLayout::new(panel, notes),
        }
    }

    /// The wheel stays on the stage. Its settings may cover other parts of the window.
    pub fn wheel(&self, wheel: &Wheel) -> WheelLayout {
        WheelLayout { anchor: wheel.anchor(self.stage), window: self.whole }
    }
}
