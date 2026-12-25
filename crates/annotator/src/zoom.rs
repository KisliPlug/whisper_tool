//! How large the picture is shown.

const SMALLEST: f64 = 0.2;
const LARGEST: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// Screen pixels per picture pixel, with three decimals.
    factor: f64,
    /// What rounding took from the last turn of the wheel. The exact factor is so many times as large.
    rest: f64,
    /// The whole picture stays visible until the user zooms.
    follows_window: bool,
}

impl Default for Zoom {
    fn default() -> Self {
        Self::FITTED
    }
}

impl Zoom {
    /// In its own size, or smaller when the window has less room.
    pub const FITTED: Self = Self { factor: 1.0, rest: 1.0, follows_window: true };
    pub const OWN_SIZE: Self = Self { follows_window: false, ..Self::FITTED };
    /// One press of `Ctrl++` or `Ctrl+-`.
    pub const KEY_STEP: f64 = 1.2;

    pub fn factor(self) -> f64 {
        self.factor
    }

    pub fn follows_window(self) -> bool {
        self.follows_window
    }

    #[must_use]
    pub fn enlarged(self, step: f64) -> Self {
        Self::chosen(self.factor * step)
    }

    #[must_use]
    pub fn reduced(self, step: f64) -> Self {
        Self::chosen(self.factor / step)
    }

    /// With the mouse wheel, forwards to enlarge. A touchpad sends small parts of a notch, and they add up.
    #[must_use]
    pub fn turned(self, notches: f64) -> Self {
        const NOTCH: f64 = 1.12;
        let exact = (self.factor * self.rest * NOTCH.powf(notches)).clamp(SMALLEST, LARGEST);
        let chosen = Self::chosen(exact);
        Self { rest: exact / chosen.factor, ..chosen }
    }

    /// Call it whenever the window may have another size. Both sizes are in screen pixels, that of the picture
    /// without any zoom.
    #[must_use]
    pub fn in_window(self, picture: (f64, f64), room: (f64, f64)) -> Self {
        if !self.follows_window {
            return self;
        }
        let largest = (room.0 / picture.0).min(room.1 / picture.1).min(1.0);
        Self { factor: ((largest * 1000.0).floor() / 1000.0).max(SMALLEST), ..self }
    }

    fn chosen(factor: f64) -> Self {
        let factor = ((factor * 1000.0).round() / 1000.0).clamp(SMALLEST, LARGEST);
        Self { factor, ..Self::OWN_SIZE }
    }
}
