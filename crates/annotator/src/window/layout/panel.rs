//! The panel on the right: the notes, the look of what is drawn, and saving.

use super::SettingsLayout;
use crate::color::StrokeColor;
use crate::geometry::Area;

#[derive(Clone, Copy, Debug)]
pub struct PanelLayout {
    pub whole: Area,
    pub title: Area,
    pub new_note: Area,
    /// The rows of the notes. They are scrolled when there are too many.
    pub notes: Area,
    pub note_text: Area,
    pub colors: Area,
    pub settings: SettingsLayout,
    pub save: Area,
    pub save_to_clipboard: Area,
    pub save_pictures: Area,
    pub cancel: Area,
    /// Below the notes, and above the buttons for saving.
    pub dividers: [Area; 2],
}

impl PanelLayout {
    pub const WIDTH: f64 = SettingsLayout::WIDTH + 2.0 * Self::PADDING;
    /// Of a note, without the gap below it.
    pub const NOTE_HEIGHT: f64 = 34.0;
    pub const NOTE_STEP: f64 = 36.0;
    const PADDING: f64 = 16.0;
    const GAP: f64 = 8.0;
    /// Around the lines between the parts.
    const DIVIDER_ROOM: f64 = 33.0;
    const COLORS_HEIGHT: f64 = 24.0;
    /// Between the colors and the sliders.
    const COLORS_GAP: f64 = 14.0;
    const LOWEST_NOTE_TEXT: f64 = 76.0;
    const HIGHEST_NOTE_TEXT: f64 = 200.0;

    pub fn new(whole: Area, notes: usize) -> Self {
        let row =
            |y: f64, height: f64| whole.part((Self::PADDING, y - whole.y), (SettingsLayout::WIDTH, height));
        let title = row(whole.y + 12.0, 28.0);
        // The buttons for saving are always at the bottom.
        let small_buttons = row(whole.bottom() - Self::PADDING - 34.0, 34.0);
        let save = row(small_buttons.y - Self::GAP - 40.0, 40.0);

        let list_top = title.bottom() + 6.0;
        let look_height = Self::COLORS_HEIGHT + Self::COLORS_GAP + SettingsLayout::HEIGHT;
        let below_notes = 2.0 * Self::DIVIDER_ROOM + look_height;
        let room = save.y - below_notes - list_top - Self::GAP;
        let list_height = (notes as f64 * Self::NOTE_STEP - (Self::NOTE_STEP - Self::NOTE_HEIGHT))
            .min(room - Self::LOWEST_NOTE_TEXT);
        let notes = row(list_top, list_height.max(Self::NOTE_HEIGHT));
        let text_height = (room - notes.height).clamp(Self::LOWEST_NOTE_TEXT, Self::HIGHEST_NOTE_TEXT);
        let note_text = row(notes.bottom() + Self::GAP, text_height);

        let colors = row(note_text.bottom() + Self::DIVIDER_ROOM, Self::COLORS_HEIGHT);
        let settings = row(colors.bottom() + Self::COLORS_GAP, SettingsLayout::HEIGHT);
        let divider = |above: f64| whole.part((0.0, above + 16.0 - whole.y), (whole.width, 1.0));
        Self {
            whole,
            title,
            new_note: title.part((title.width - 28.0, 0.0), (28.0, 28.0)),
            notes,
            note_text,
            colors,
            settings: SettingsLayout::at(settings.top_left()),
            save,
            save_to_clipboard: third(small_buttons, 0),
            save_pictures: third(small_buttons, 1),
            cancel: third(small_buttons, 2),
            dividers: [divider(note_text.bottom()), divider(save.y - Self::DIVIDER_ROOM)],
        }
    }

    pub fn color(self, index: usize) -> Area {
        let width = self.colors.width / StrokeColor::ALL.len() as f64;
        self.colors.part((index as f64 * width, 0.0), (width, self.colors.height))
    }
}

/// One of three buttons next to each other.
fn third(row: Area, index: usize) -> Area {
    let width = (row.width - 2.0 * PanelLayout::GAP) / 3.0;
    row.part((index as f64 * (width + PanelLayout::GAP), 0.0), (width, row.height))
}
