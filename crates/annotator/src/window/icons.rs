//! The icons of the buttons.
//!
//! The outlines come from Lucide (<https://lucide.dev>), see `licenses/lucide.txt`.

use std::sync::LazyLock;

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2, pos2};
use kurbo::{BezPath, PathEl, flatten};

use crate::tool::Tool;

/// Of the lines on the sheet of an icon.
const LINE_WIDTH: f32 = 2.0;
/// How far a drawn curve may be away from the real one, on the sheet.
const CURVE_PRECISION: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Icon {
    Arrow,
    Circle,
    Clipboard,
    Cross,
    Eraser,
    Fit,
    Gear,
    Grid,
    Letter,
    Line,
    Minus,
    Pen,
    Picture,
    Plus,
    Pointer,
    Redo,
    Save,
    Square,
    Triangle,
    Undo,
    Wheel,
}

/// One line of an icon, on its sheet.
struct Outline {
    points: Vec<Pos2>,
    closed: bool,
}

/// Every icon with its lines, in the order of [`Icon`].
const ICONS: [(Icon, &str); 21] = [
    (Icon::Arrow, "M7 7h10v10M7 17 17 7"),
    (Icon::Circle, "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z"),
    (
        Icon::Clipboard,
        "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z\
         M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
    ),
    (Icon::Cross, "M18 6 6 18M6 6l12 12"),
    (
        Icon::Eraser,
        "M21 21H8a2 2 0 0 1-1.42-.587l-3.994-3.999a2 2 0 0 1 0-2.828l10-10a2 2 0 0 1 2.829 0\
         l5.999 6a2 2 0 0 1 0 2.828L12.834 21M5.082 11.09l8.828 8.828",
    ),
    (
        Icon::Fit,
        "M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3\
         M16 21h3a2 2 0 0 0 2-2v-3",
    ),
    (
        Icon::Gear,
        "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 \
         2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 \
         2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 \
         2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915z\
         M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
    ),
    (
        Icon::Grid,
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z\
         M3 9h18M3 15h18M9 3v18M15 3v18",
    ),
    (Icon::Letter, "M12 4v16M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2M9 20h6"),
    // The others look best at about 17 points. A plain line is easier to see when it is level.
    (Icon::Line, "M1.5 12h21"),
    (Icon::Minus, "M5 12h14"),
    (
        Icon::Pen,
        "M13 21h8M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352\
         a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
    ),
    (
        Icon::Picture,
        "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588\
         A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5\
         M12 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM20 17l-1.296-1.296a2.41 2.41 0 0 0-3.408 0L9 22",
    ),
    (Icon::Plus, "M5 12h14M12 5v14"),
    (
        Icon::Pointer,
        "M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58\
         a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z",
    ),
    (Icon::Redo, "m15 14 5-5-5-5M20 9H9.5A5.5 5.5 0 0 0 4 14.5A5.5 5.5 0 0 0 9.5 20H13"),
    (
        Icon::Save,
        "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5\
         a2 2 0 0 1 2-2zM17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7M7 3v4a1 1 0 0 0 1 1h7",
    ),
    (Icon::Square, "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"),
    (Icon::Triangle, "M13.73 4a2 2 0 0 0-3.46 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3z"),
    (Icon::Undo, "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"),
    (
        Icon::Wheel,
        "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0zM16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z\
         M4.93 4.93l4.24 4.24M14.83 9.17l4.24-4.24M14.83 14.83l4.24 4.24M9.17 14.83l-4.24 4.24",
    ),
];

static OUTLINES: LazyLock<[Vec<Outline>; ICONS.len()]> =
    LazyLock::new(|| ICONS.map(|(_, path)| outlines(path)));

impl Icon {
    /// The outlines are drawn on a sheet of this size.
    pub(super) const SHEET: f32 = 24.0;

    pub(super) const fn of(tool: Tool) -> Self {
        match tool {
            Tool::Select => Self::Pointer,
            Tool::Pen => Self::Pen,
            Tool::Line => Self::Line,
            Tool::Arrow => Self::Arrow,
            Tool::Rectangle => Self::Square,
            Tool::Triangle => Self::Triangle,
            Tool::Ellipse => Self::Circle,
            Tool::Text => Self::Letter,
        }
    }

    pub(super) fn paint(self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let scale = size / Self::SHEET;
        let stroke = Stroke::new(LINE_WIDTH * scale, color);
        let corner = center - Vec2::splat(size / 2.0);
        for outline in &OUTLINES[self as usize] {
            let points: Vec<Pos2> =
                outline.points.iter().map(|point| corner + point.to_vec2() * scale).collect();
            if outline.closed {
                painter.add(Shape::closed_line(points, stroke));
                continue;
            }
            for end in points.first().into_iter().chain(points.last()) {
                painter.circle_filled(*end, stroke.width / 2.0, color);
            }
            painter.add(Shape::line(points, stroke));
        }
    }

    /// Its lines on their sheet, for a picture without a window.
    pub(super) fn path_for_drawing(self) -> Option<tiny_skia::Path> {
        let mut path = tiny_skia::PathBuilder::new();
        for outline in &OUTLINES[self as usize] {
            let (first, others) = outline.points.split_first()?;
            path.move_to(first.x, first.y);
            others.iter().for_each(|point| path.line_to(point.x, point.y));
            if outline.closed {
                path.close();
            }
        }
        path.finish()
    }
}

fn outlines(path: &str) -> Vec<Outline> {
    let path = BezPath::from_svg(path).expect("the icons are written correctly");
    let mut outlines: Vec<Outline> = Vec::new();
    flatten(path, CURVE_PRECISION, |element| match element {
        PathEl::MoveTo(point) => outlines.push(Outline { points: vec![on_sheet(point)], closed: false }),
        PathEl::LineTo(point) => outlines.last_mut().expect("a path starts with a move").add(on_sheet(point)),
        PathEl::ClosePath => outlines.last_mut().expect("a path starts with a move").close(),
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => unreachable!("only straight lines are left"),
    });
    outlines
}

impl Outline {
    fn add(&mut self, point: Pos2) {
        self.points.push(point);
    }

    /// The first point would otherwise be there twice, and the corner would have a spike.
    fn close(&mut self) {
        self.closed = true;
        if self.points.len() > 1 && self.points[0].distance(self.points[self.points.len() - 1]) < 0.01 {
            self.points.pop();
        }
    }
}

fn on_sheet(point: kurbo::Point) -> Pos2 {
    pos2(point.x as f32, point.y as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_fits_on_its_sheet() {
        let sheet = eframe::egui::Rect::from_min_size(Pos2::ZERO, Vec2::splat(Icon::SHEET));
        for (icon, _) in ICONS {
            let points: Vec<_> = OUTLINES[icon as usize].iter().flat_map(|outline| &outline.points).collect();
            assert!(points.len() > 1, "{icon:?}");
            assert!(points.iter().all(|point| sheet.contains(**point)), "{icon:?}: {points:?}");
        }
    }

    #[test]
    fn the_icons_are_listed_in_order() {
        for (place, (icon, _)) in ICONS.into_iter().enumerate() {
            assert_eq!(icon as usize, place, "{icon:?}");
        }
    }
}
