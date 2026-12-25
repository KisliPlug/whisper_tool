//! The colors of the drawing tools.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeColor {
    #[default]
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    White,
    Black,
}

impl StrokeColor {
    /// In the order of the color ring, clockwise from the top.
    pub const ALL: [Self; 9] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Purple,
        Self::White,
        Self::Black,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::White => "white",
            Self::Black => "black",
        }
    }

    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Red => [0xff, 0x2a, 0x2a],
            Self::Orange => [0xf9, 0x73, 0x16],
            Self::Yellow => [0xfa, 0xcc, 0x15],
            Self::Green => [0x22, 0xc5, 0x5e],
            Self::Cyan => [0x06, 0xb6, 0xd4],
            Self::Blue => [0x1e, 0x90, 0xff],
            Self::Purple => [0xa8, 0x55, 0xf7],
            Self::White => [0xff, 0xff, 0xff],
            Self::Black => [0x11, 0x11, 0x11],
        }
    }

    /// `#rrggbb`, as `annotations.json` has it.
    pub fn hex(self) -> String {
        let [red, green, blue] = self.rgb();
        format!("#{red:02x}{green:02x}{blue:02x}")
    }
}
