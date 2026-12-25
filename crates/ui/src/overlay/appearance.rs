//! Colors and fonts of the popup and the recording indicator.

use crate::color::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The frame, and the level meter inside it.
    pub border: Color,
    pub background: Color,
    pub title: Color,
}

pub const DONE: Palette =
    Palette { border: Color(0x16a34a), background: Color(0xdcfce7), title: Color(0x15803d) };
pub const FAILED: Palette =
    Palette { border: Color(0xdc2626), background: Color(0xfee2e2), title: Color(0x991b1b) };
pub const VOICE: Palette =
    Palette { border: Color(0x16a34a), background: Color(0xf0fdf4), title: Color(0x15803d) };
pub const COMMAND: Palette =
    Palette { border: Color(0x9333ea), background: Color(0xfaf5ff), title: Color(0x6b21a8) };

pub const TEXT: Color = Color(0x111827);
pub const MUTED_TEXT: Color = Color(0x4b5563);

/// What a text is for. Each role has a font of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRole {
    PopupTitle,
    PopupSubject,
    PopupText,
    IndicatorTitle,
    IndicatorDevice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontSpec {
    pub face: &'static str,
    pub points: i32,
    pub weight: i32,
}

impl FontRole {
    pub const ALL: [Self; 5] =
        [Self::PopupTitle, Self::PopupSubject, Self::PopupText, Self::IndicatorTitle, Self::IndicatorDevice];

    pub const fn spec(self) -> FontSpec {
        const NORMAL: i32 = 400;
        const BOLD: i32 = 700;
        let (face, points, weight) = match self {
            Self::PopupTitle => ("Segoe UI", 12, BOLD),
            Self::PopupSubject => ("Consolas", 11, BOLD),
            Self::PopupText => ("Segoe UI", 10, NORMAL),
            Self::IndicatorTitle => ("Segoe UI", 11, BOLD),
            Self::IndicatorDevice => ("Segoe UI", 9, NORMAL),
        };
        FontSpec { face, points, weight }
    }
}

impl FontSpec {
    /// Height in pixels, rounded half up.
    pub const fn pixels(&self, dots_per_inch: i32) -> i32 {
        const POINTS_PER_INCH: i32 = 72;
        (2 * self.points * dots_per_inch + POINTS_PER_INCH) / (2 * POINTS_PER_INCH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_heights_are_rounded_half_up() {
        let height = |role: FontRole, dots_per_inch| role.spec().pixels(dots_per_inch);
        // 9 points: 12.0, 13.5 and 15.0 pixels.
        assert_eq!(
            [96, 108, 120].map(|resolution| height(FontRole::IndicatorDevice, resolution)),
            [12, 14, 15]
        );
        // 11 points: 14.67 pixels.
        assert_eq!(height(FontRole::PopupSubject, 96), 15);
    }
}
