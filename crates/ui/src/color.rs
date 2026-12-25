//! A color without transparency.

/// `0xRRGGBB`, as in a style sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    /// Windows drawing functions expect `0x00BBGGRR`.
    pub(crate) const fn for_gdi(self) -> u32 {
        self.0.swap_bytes() >> 8
    }

    /// The order of the bytes in pictures.
    pub(crate) const fn blue_green_red(self) -> [u8; 3] {
        let [blue, green, red, _] = self.0.to_le_bytes();
        [blue, green, red]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_reordered_for_windows() {
        assert_eq!(Color(0x11_22_33).for_gdi(), 0x33_22_11);
        assert_eq!(Color(0x11_22_33).blue_green_red(), [0x33, 0x22, 0x11]);
    }
}
