//! The wheel around its anchor, and the settings next to it.

use std::f64::consts::TAU;

use super::SettingsLayout;
use crate::geometry::{Area, Offset, Point};
use crate::wheel::Section;

#[derive(Clone, Copy, Debug)]
pub struct WheelLayout {
    pub anchor: Point,
    pub window: Area,
}

/// What a place of the wheel belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelPart {
    /// The dot in the middle. Nothing else is there while the wheel is closed.
    Dot,
    /// The settings next to the wheel.
    Settings,
    Section(Section),
    /// A button of the ring, counted clockwise from the top.
    Button(usize),
    /// The rest of the square around the wheel. Presses there do not reach the picture.
    Gap,
}

impl WheelLayout {
    pub const DISC_RADIUS: f64 = 108.0;
    pub const MENU_RADIUS: f64 = 49.0;
    pub const DOT_RADIUS: f64 = 25.0;
    pub const BUTTON_RADIUS: f64 = 21.0;
    /// Of the dot that stands for the closed wheel.
    pub const CLOSED_DOT_RADIUS: f64 = 16.0;
    /// Of each ring: the one with the tools and the one with the colors.
    pub const BUTTONS: usize = 9;
    const RING_RADIUS: f64 = 82.0;
    /// Half the side of the square in which no press reaches the picture.
    const REACH: f64 = 122.0;

    pub fn whole(self) -> Area {
        square(self.anchor, Self::REACH)
    }

    /// The middle of a button of the ring, counted clockwise from the top.
    pub fn button(self, index: usize) -> Point {
        let angle = (index as f64 / Self::BUTTONS as f64 - 0.25) * TAU;
        self.anchor
            .moved_by(Offset { x: angle.cos() * Self::RING_RADIUS, y: angle.sin() * Self::RING_RADIUS })
    }

    /// On the right, or on the left where the window ends too early.
    pub fn settings(self) -> WheelSettingsLayout {
        const WIDTH: f64 = WheelSettingsLayout::WIDTH;
        const HEIGHT: f64 = WheelSettingsLayout::HEIGHT;
        let distance = Self::DISC_RADIUS + 12.0;
        let on_the_right = self.anchor.x + distance;
        let x = if on_the_right + WIDTH <= self.window.right() {
            on_the_right
        } else {
            self.anchor.x - distance - WIDTH
        };
        let lowest = self.window.bottom() - HEIGHT;
        let y = (self.anchor.y - HEIGHT / 2.0).min(lowest).max(self.window.y);
        WheelSettingsLayout { whole: Area::new(x, y, WIDTH, HEIGHT) }
    }

    /// `None` when the place does not belong to the wheel. `open` is the section that the wheel shows.
    pub fn part_at(self, place: Point, open: Option<Section>) -> Option<WheelPart> {
        let distance = place.distance_to(self.anchor);
        let Some(open) = open else {
            return (distance <= Self::CLOSED_DOT_RADIUS).then_some(WheelPart::Dot);
        };
        if distance <= Self::DOT_RADIUS {
            return Some(WheelPart::Dot);
        }
        if open == Section::Settings && self.settings().whole.contains(place, 0.0) {
            return Some(WheelPart::Settings);
        }
        if distance <= Self::MENU_RADIUS {
            return Some(WheelPart::Section(self.section_at(place)));
        }
        let is_on_button = |index: &usize| place.distance_to(self.button(*index)) <= Self::BUTTON_RADIUS;
        let button = (0..Self::BUTTONS).find(is_on_button).map(WheelPart::Button);
        button.or_else(|| self.whole().contains(place, 0.0).then_some(WheelPart::Gap))
    }

    fn section_at(self, place: Point) -> Section {
        if place.y < self.anchor.y {
            Section::Tools
        } else if place.x < self.anchor.x {
            Section::Colors
        } else {
            Section::Settings
        }
    }
}

/// The settings next to the wheel.
#[derive(Clone, Copy, Debug)]
pub struct WheelSettingsLayout {
    pub whole: Area,
}

impl WheelSettingsLayout {
    pub const WIDTH: f64 = SettingsLayout::WIDTH + 2.0 * Self::PADDING;
    pub const HEIGHT: f64 = SettingsLayout::HEIGHT + Self::CLEAR_HEIGHT + 12.0 + 2.0 * Self::PADDING;
    const PADDING: f64 = 16.0;
    const CLEAR_HEIGHT: f64 = 34.0;

    pub fn settings(self) -> SettingsLayout {
        SettingsLayout::at(self.whole.part((Self::PADDING, Self::PADDING), (0.0, 0.0)).top_left())
    }

    pub fn clear(self) -> Area {
        let y = Self::HEIGHT - Self::PADDING - Self::CLEAR_HEIGHT;
        self.whole.part((Self::PADDING, y), (SettingsLayout::WIDTH, Self::CLEAR_HEIGHT))
    }
}

fn square(center: Point, half_side: f64) -> Area {
    Area::new(center.x - half_side, center.y - half_side, 2.0 * half_side, 2.0 * half_side)
}
