//! The bar below the picture.

use crate::geometry::Area;

#[derive(Clone, Copy, Debug)]
pub struct StatusBarLayout {
    pub whole: Area,
}

impl StatusBarLayout {
    pub const HEIGHT: f64 = 36.0;
    const BUTTON: f64 = 28.0;
    const MARGIN: f64 = 8.0;
    const ZOOM_WIDTH: f64 = 56.0;

    pub fn undo(self) -> Area {
        self.button(Self::MARGIN)
    }

    pub fn redo(self) -> Area {
        self.button(Self::MARGIN + Self::BUTTON + 2.0)
    }

    pub fn picture_size(self) -> Area {
        self.whole.part((78.0, 0.0), (120.0, Self::HEIGHT))
    }

    pub fn zoom_out(self) -> Area {
        self.button(self.zoom_left() - Self::BUTTON)
    }

    /// The factor. A click brings back the own size of the picture.
    pub fn zoom(self) -> Area {
        self.whole.part((self.zoom_left(), 4.0), (Self::ZOOM_WIDTH, Self::BUTTON))
    }

    pub fn zoom_in(self) -> Area {
        self.button(self.zoom_left() + Self::ZOOM_WIDTH)
    }

    pub fn fit(self) -> Area {
        self.button(self.fit_left())
    }

    fn fit_left(self) -> f64 {
        self.whole.width - Self::MARGIN - Self::BUTTON
    }

    fn zoom_left(self) -> f64 {
        self.fit_left() - 6.0 - Self::BUTTON - Self::ZOOM_WIDTH
    }

    fn button(self, x: f64) -> Area {
        self.whole.part((x, 4.0), (Self::BUTTON, Self::BUTTON))
    }
}
