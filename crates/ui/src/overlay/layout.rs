//! Places texts below each other. The popup and the recording indicator share these rules.

use super::appearance::{FontRole, Palette};
use super::line_breaking::{is_break, wrap};
use crate::color::Color;

/// Between the edge of a label and its text.
const LABEL_INSET: i32 = 3;
const SMALLEST_DISTANCE_TO_SCREEN_EDGE: i32 = 16;

/// In pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

/// Measures text in pixels.
pub trait TextMeasure {
    fn line_metrics(&self, role: FontRole) -> LineMetrics;

    fn width(&self, role: FontRole, text: &str) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineMetrics {
    pub ascent: i32,
    pub descent: i32,
}

/// Everything that is needed to draw a window. Positions count from its upper left corner.
#[derive(Clone, Debug)]
pub struct WindowLayout {
    pub size: Size,
    pub frame_width: i32,
    pub palette: Palette,
    pub labels: Vec<Label>,
    pub meter: Option<MeterArea>,
}

/// The place of the level meter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterArea {
    pub left: i32,
    pub top: i32,
    pub size: Size,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub role: FontRole,
    pub color: Color,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub left: i32,
    pub baseline: i32,
}

/// A text that has no place yet.
pub(super) struct Row<'a> {
    pub(super) role: FontRole,
    pub(super) color: Color,
    pub(super) text: &'a str,
    /// Without a limit the text breaks at line feeds only.
    pub(super) widest_line: Option<i32>,
    pub(super) gap_above: i32,
    pub(super) gap_below: i32,
}

pub(super) enum Alignment {
    /// All labels are as wide as the widest one, and their texts begin at the same distance.
    Left,
    /// Every label is as wide as its own text and sits in the middle of the window.
    Center,
}

/// The part of a window that holds the texts.
pub(super) struct Column {
    pub(super) alignment: Alignment,
    /// On both sides, frame included.
    pub(super) margin: i32,
    pub(super) smallest_width: i32,
    pub(super) top: i32,
}

pub(super) struct Stack {
    /// Width of the window, margins included.
    pub(super) window_width: i32,
    pub(super) bottom: i32,
    pub(super) labels: Vec<Label>,
}

/// Puts the rows below each other.
pub(super) fn stack(measure: &dyn TextMeasure, rows: Vec<Row<'_>>, column: &Column) -> Stack {
    let rows: Vec<_> = rows.into_iter().map(|row| MeasuredRow::new(measure, row)).collect();
    let widest = rows.iter().map(|row| row.width).max().unwrap_or(0).max(column.smallest_width);
    let mut bottom = column.top;
    let labels = rows.into_iter().map(|measured| {
        let gap_below = measured.row.gap_below;
        let label = measured.place(column, widest, bottom);
        bottom = label.top + label.height + gap_below;
        label
    });
    let labels = labels.collect();
    Stack { window_width: widest + 2 * column.margin, bottom, labels }
}

/// Keeps a window away from the left and the upper edge of the screen, even if it is larger.
pub(super) fn on_screen(left: i32, top: i32) -> (i32, i32) {
    (left.max(SMALLEST_DISTANCE_TO_SCREEN_EDGE), top.max(SMALLEST_DISTANCE_TO_SCREEN_EDGE))
}

struct MeasuredRow<'a> {
    row: Row<'a>,
    /// Each line with its width, not counting the spaces at its end.
    lines: Vec<(&'a str, i32)>,
    metrics: LineMetrics,
    /// Of the label, not only of the text.
    width: i32,
}

impl<'a> MeasuredRow<'a> {
    fn new(measure: &dyn TextMeasure, row: Row<'a>) -> Self {
        let width = |text: &str| measure.width(row.role, text);
        let lines = wrap(row.text, row.widest_line, &width);
        // Only the spaces at the very end of the text make its label wider.
        let last = lines.last().map_or(0, |line| width(line));
        let lines: Vec<_> =
            lines.into_iter().map(|line| (line, width(line.trim_end_matches(is_break)))).collect();
        let widest = lines.iter().map(|&(_, width)| width).fold(last, i32::max);
        Self { lines, metrics: measure.line_metrics(row.role), width: widest + 2 * LABEL_INSET, row }
    }

    /// Finds the place below `bottom`, the end of the label above.
    fn place(self, column: &Column, widest: i32, bottom: i32) -> Label {
        let Self { row, lines, metrics, width } = self;
        let width = match column.alignment {
            Alignment::Left => widest,
            Alignment::Center => width,
        };
        let left = column.margin + (widest - width) / 2;
        let top = bottom + row.gap_above;
        let line_height = metrics.ascent + metrics.descent;
        let indent = |line_width: i32| match column.alignment {
            Alignment::Left => 0,
            Alignment::Center => (width - 2 * LABEL_INSET - line_width) / 2,
        };
        let height = lines.len() as i32 * line_height + 2 * LABEL_INSET;
        let first_baseline = top + LABEL_INSET + metrics.ascent;
        let lines = lines.into_iter().zip(0..).map(|((text, line_width), number)| Line {
            text: text.to_owned(),
            left: left + LABEL_INSET + indent(line_width),
            baseline: first_baseline + number * line_height,
        });
        Label { role: row.role, color: row.color, left, top, width, height, lines: lines.collect() }
    }
}
