//! The tools of the wheel.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pen,
    Line,
    Arrow,
    Rectangle,
    Triangle,
    Ellipse,
    Text,
}

impl Tool {
    /// In the order of the tool ring, clockwise from the top.
    pub const ALL: [Self; 8] = [
        Self::Select,
        Self::Pen,
        Self::Line,
        Self::Arrow,
        Self::Rectangle,
        Self::Triangle,
        Self::Ellipse,
        Self::Text,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Pen => "Pen",
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::Rectangle => "Rect",
            Self::Triangle => "Triangle",
            Self::Ellipse => "Circle",
            Self::Text => "Text",
        }
    }

    /// The key that picks the tool.
    pub const fn letter(self) -> char {
        match self {
            Self::Select => 'S',
            Self::Pen => 'P',
            Self::Line => 'L',
            Self::Arrow => 'A',
            Self::Rectangle => 'R',
            Self::Triangle => 'G',
            Self::Ellipse => 'C',
            Self::Text => 'T',
        }
    }

    pub fn by_letter(letter: char) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.letter() == letter.to_ascii_uppercase())
    }
}
