//! Stroke width, text size and grid: their limits, and how the user changes them.

use crate::document::Document;
use crate::item::Item;

use super::Editor;

/// What a slider can be set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    pub lowest: u32,
    pub highest: u32,
    pub step: u32,
}

pub const STROKE_WIDTHS: Scale = Scale { lowest: 1, highest: 40, step: 1 };
pub const FONT_SIZES: Scale = Scale { lowest: 10, highest: 96, step: 2 };
pub const GRID_SIZES: Scale = Scale { lowest: 5, highest: 80, step: 5 };

impl Scale {
    pub fn limit(self, value: u32) -> u32 {
        value.clamp(self.lowest, self.highest)
    }

    pub fn above(self, value: u32) -> u32 {
        self.limit(value + self.step)
    }

    pub fn below(self, value: u32) -> u32 {
        self.limit(value.saturating_sub(self.step))
    }

    /// A tenth of the slider farther.
    pub fn far_above(self, value: u32) -> u32 {
        self.limit(value + self.page())
    }

    pub fn far_below(self, value: u32) -> u32 {
        self.limit(value.saturating_sub(self.page()))
    }

    /// The value at a place of the slider, from 0 at the left end to 1 at the right one.
    pub fn at(self, place: f64) -> u32 {
        let steps = place.clamp(0.0, 1.0) * self.length() / f64::from(self.step);
        self.limit(self.lowest + steps.round() as u32 * self.step)
    }

    /// The opposite of [`Self::at`].
    pub fn place_of(self, value: u32) -> f64 {
        f64::from(self.limit(value) - self.lowest) / self.length()
    }

    fn length(self) -> f64 {
        f64::from(self.highest - self.lowest)
    }

    /// Whole steps.
    fn page(self) -> u32 {
        (self.length() / 10.0 / f64::from(self.step)).round() as u32 * self.step
    }
}

/// What the sliders change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    StrokeWidth,
    FontSize,
    GridSize,
}

impl Setting {
    /// From the top to the bottom.
    pub const ALL: [Self; 3] = [Self::StrokeWidth, Self::FontSize, Self::GridSize];

    pub const fn label(self) -> &'static str {
        match self {
            Self::StrokeWidth => "Stroke",
            Self::FontSize => "Text",
            Self::GridSize => "Pixel grid",
        }
    }

    pub const fn scale(self) -> Scale {
        match self {
            Self::StrokeWidth => STROKE_WIDTHS,
            Self::FontSize => FONT_SIZES,
            Self::GridSize => GRID_SIZES,
        }
    }
}

impl Editor {
    pub fn value_of(&self, setting: Setting) -> u32 {
        match setting {
            Setting::StrokeWidth => self.stroke_width(),
            Setting::FontSize => self.font_size(),
            Setting::GridSize => self.grid.size,
        }
    }

    pub fn set(&mut self, setting: Setting, value: u32) {
        match setting {
            Setting::StrokeWidth => self.set_stroke_width(value),
            Setting::FontSize => self.set_font_size(value),
            Setting::GridSize => self.set_grid_size(value),
        }
    }

    /// Of the only selected item if it has a stroke, otherwise of the next item.
    pub fn stroke_width(&self) -> u32 {
        self.single_selected()
            .filter(|item| !item.is_text())
            .map_or(self.style.width, |item| item.style.width)
    }

    pub fn set_stroke_width(&mut self, width: u32) {
        let width = STROKE_WIDTHS.limit(width);
        self.style.width = width;
        if self.single_selected().is_some_and(|item| !item.is_text()) {
            self.adjust_selected(|item| item.style.width = width);
        }
    }

    /// Of the only selected item if it is a text, otherwise of the next item.
    pub fn font_size(&self) -> u32 {
        self.single_selected()
            .filter(|item| item.is_text())
            .map_or(self.style.font_size, |item| item.style.font_size)
    }

    pub fn set_font_size(&mut self, size: u32) {
        let size = FONT_SIZES.limit(size);
        self.style.font_size = size;
        if self.single_selected().is_some_and(Item::is_text) {
            self.adjust_selected(|item| item.style.font_size = size);
        }
    }

    pub fn set_grid_size(&mut self, size: u32) {
        self.grid.size = GRID_SIZES.limit(size);
    }

    pub fn toggle_snapping(&mut self) {
        self.grid.snapping = !self.grid.snapping;
    }

    /// The user holds a slider. All changes until [`Self::finish_adjusting`] are one undo step.
    pub fn keep_adjusting(&mut self) {
        self.before_adjustment.get_or_insert_with(|| self.document.clone());
    }

    /// The user holds no slider.
    pub fn finish_adjusting(&mut self) {
        if let Some(before) = self.before_adjustment.take() {
            self.record_if_changed(before);
        }
    }

    fn adjust_selected(&mut self, edit: impl Fn(&mut Item)) {
        let selection = self.selection.clone();
        let edit_all = |document: &mut Document| {
            document.items.iter_mut().filter(|item| selection.contains(&item.id)).for_each(&edit);
        };
        if self.before_adjustment.is_some() {
            edit_all(&mut self.document);
        } else {
            self.change(edit_all);
        }
    }
}
