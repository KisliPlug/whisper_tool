//! The sliders and the switch for snapping. The panel has them, and the wheel too.

use crate::editor::Setting;
use crate::geometry::{Area, Point};

#[derive(Clone, Copy, Debug)]
pub struct SettingsLayout {
    pub whole: Area,
}

/// One setting with its slider.
#[derive(Clone, Copy, Debug)]
pub struct SettingRow {
    /// The name on the left, the value on the right.
    pub text: Area,
    pub minus: Area,
    pub slider: Area,
    pub plus: Area,
}

impl SettingsLayout {
    pub const WIDTH: f64 = 240.0;
    pub const HEIGHT: f64 = Self::ROWS_HEIGHT + Self::SNAPPING_HEIGHT;
    const ROW_STEP: f64 = 52.0;
    const ROWS_HEIGHT: f64 = Setting::ALL.len() as f64 * Self::ROW_STEP;
    const SNAPPING_HEIGHT: f64 = 28.0;

    pub fn at(corner: Point) -> Self {
        Self { whole: Area::new(corner.x, corner.y, Self::WIDTH, Self::HEIGHT) }
    }

    pub fn row(self, index: usize) -> SettingRow {
        const BUTTON: f64 = 24.0;
        const GAP: f64 = 6.0;
        let y = index as f64 * Self::ROW_STEP;
        let below_text = |x: f64, width: f64| self.whole.part((x, y + 20.0), (width, BUTTON));
        SettingRow {
            text: self.whole.part((0.0, y), (Self::WIDTH, 18.0)),
            minus: below_text(0.0, BUTTON),
            slider: below_text(BUTTON + GAP, Self::WIDTH - 2.0 * (BUTTON + GAP)),
            plus: below_text(Self::WIDTH - BUTTON, BUTTON),
        }
    }

    pub fn snapping(self) -> Area {
        self.whole.part((0.0, Self::ROWS_HEIGHT), (Self::WIDTH, Self::SNAPPING_HEIGHT))
    }
}
