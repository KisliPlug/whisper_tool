//! Texts on the saved picture.

use tiny_skia::Pixmap;
use tool_annotator::color::StrokeColor;
use tool_annotator::geometry::{Area, Point};
use tool_annotator::item::{Item, ItemId, NoteId, Shape, Style, TextBox};
use tool_annotator::render::{Renderer, View};
use tool_core::screen::RgbImage;

use crate::pictures::renderer;

const SIDE: usize = 400;
const LEFT: f64 = 20.0;
const TOP: f64 = 20.0;

/// The former window was measured with Segoe UI.
#[cfg(windows)]
#[test]
fn letters_stand_where_the_window_showed_them() {
    use crate::recorded::{cases, number, whole};

    let mut renderer = renderer();
    for case in cases("text_placement") {
        let font_size = whole(&case.input["font_size"]);
        let picture = drawn(&mut renderer, "H\nH", font_size, 300.0);
        let first = TOP + number(&case.output["screen_first_baseline_y"]);
        let expected = [first, first + number(&case.output["screen_line_height"])];
        let ends = line_ends(&picture);
        assert_eq!(ends.len(), expected.len(), "size {font_size}: {ends:?}");
        for (end, expected) in ends.iter().zip(expected) {
            assert!((end - expected).abs() <= 1.0, "size {font_size}: {end} instead of {expected}");
        }
        // The space next to the outer letters belongs to the width as well.
        let share =
            ink_width(&drawn(&mut renderer, "Hxg", font_size, 300.0)) / number(&case.output["width_of_Hxg"]);
        assert!((0.8..=1.05).contains(&share), "size {font_size}: {share}");
    }
}

#[test]
fn a_box_breaks_its_text_into_lines() {
    let mut renderer = renderer();
    let mut lines = |text: &str, width: f64| broken(&mut renderer, text, width);
    assert_eq!(lines("one two", 300.0), ["one two"]);
    assert_eq!(lines("one\n\ntwo\n", 300.0), ["one", "", "two", ""]);
    assert_eq!(lines("one two", 50.0), ["one ", "two"]);
    // A word without any blank is broken inside.
    let word = "abcdefghijklmnopqrstuvwxyz";
    let parts = lines(word, 60.0);
    assert!(parts.len() > 2, "{parts:?}");
    assert_eq!(parts.concat(), word);
    // Written from the right to the left, and with a letter that has a form of its own at the end.
    assert_eq!(lines("\u{5E9}\u{5DC}\u{5D5}\u{5DD}\nab", 300.0).last().map(String::as_str), Some("ab"));
}

/// The lines of a text in a box of this width.
fn broken(renderer: &mut Renderer, text: &str, width: f64) -> Vec<String> {
    let text = TextBox { area: Area::new(0.0, 0.0, width, 20.0), text: text.to_owned() };
    renderer.text().break_lines(&text, Style::default()).lines().map(str::to_owned).collect()
}

/// The narrowest box that has the text on one line.
fn width_for(renderer: &mut Renderer, text: &str) -> f64 {
    let mut widths = (20..1000).map(f64::from);
    widths.find(|width| broken(renderer, text, *width).len() == 1).expect("the text is short")
}

#[test]
fn blanks_stay_at_the_end_of_a_line() {
    let mut renderer = renderer();
    let width = width_for(&mut renderer, "one two");
    assert_eq!(broken(&mut renderer, "one two ", width), ["one two "]);
    assert_eq!(broken(&mut renderer, "one two \t  one", width), ["one two \t  ", "one"]);
    // Blanks at the start of a paragraph were typed there on purpose.
    assert_eq!(broken(&mut renderer, "one two\n  one", width), ["one two", "  one"]);

    let text = "a bb  ccc   dddd e-f ggg/h i";
    for width in (20..200).map(f64::from) {
        let lines = broken(&mut renderer, text, width);
        assert_eq!(lines.concat(), text);
        assert!(lines.iter().all(|line| !line.starts_with(' ')), "{width}: {lines:?}");
    }
}

#[test]
fn a_word_may_go_on_after_its_hyphen() {
    let mut renderer = renderer();
    let width = width_for(&mut renderer, "well-known") - 1.0;
    assert_eq!(broken(&mut renderer, "well-known", width), ["well-", "known"]);
    // Nothing is broken before a punctuation mark.
    let width = width_for(&mut renderer, "one two");
    assert_eq!(broken(&mut renderer, "one two!", width), ["one ", "two!"]);
}

#[test]
fn a_sign_of_several_characters_stays_together() {
    const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let mut renderer = renderer();
    let lines = broken(&mut renderer, &FAMILY.repeat(4), 20.0);
    assert!(lines.len() > 1, "{lines:?}");
    assert!(lines.iter().all(|line| line.replace(FAMILY, "").is_empty()), "{lines:?}");
}

/// Marks that belong to the letter before them, but there is none. The font of the system draws something else
/// in its place.
#[cfg(windows)]
#[test]
fn marks_without_a_letter_do_not_move_line_breaks() {
    let mut renderer = renderer();
    let mut last_line = |text: &str| {
        let text = TextBox { area: Area::new(0.0, 0.0, 300.0, 20.0), text: text.to_owned() };
        renderer.text().break_lines(&text, Style::default()).lines().last().map(str::to_owned)
    };
    assert_eq!(last_line("\u{FE0F} Внимание\nИсправить").as_deref(), Some("Исправить"));
    assert_eq!(last_line("\u{FE0F}\n").as_deref(), Some(""));
}

#[test]
fn many_large_letters_do_not_replace_each_other() {
    let letters: Vec<char> = ('А'..='я').chain('a'..='z').collect();
    let lines: Vec<String> = letters.chunks(15).map(|line| line.iter().collect()).collect();
    let alone = enlarged_first_line(&lines[0]);
    let among_others = enlarged_first_line(&lines.join("\n"));
    assert!(alone.pixels().iter().any(|pixel| pixel.alpha() > 0));
    assert!(alone == among_others);
}

/// In the largest size, at the largest zoom.
fn enlarged_first_line(text: &str) -> Pixmap {
    const LINE: (u32, u32) = (7500, 600);
    let style = Style { font_size: 96, ..Style::default() };
    let area = Area::new(0.0, 0.0, 1500.0, 120.0);
    let shape = Shape::Text(TextBox { area, text: text.to_owned() });
    let item = Item { id: ItemId(1), note: NoteId(1), style, shape };
    let mut pixels = Pixmap::new(LINE.0, LINE.1).expect("the size is not zero");
    let view = View { origin: Point::new(0.0, 0.0), scale: 5.0 };
    renderer().draw([&item], view, &mut pixels.as_mut());
    pixels
}

#[test]
fn a_text_goes_on_below_its_box() {
    let picture = drawn(&mut renderer(), "H\nH\nH\nH", 20, 100.0);
    let lowest = *line_ends(&picture).last().expect("letters were drawn");
    assert!(lowest > TOP + BOX_HEIGHT, "{lowest}");
}

const BOX_HEIGHT: f64 = 40.0;

/// Black letters on white.
fn drawn(renderer: &mut Renderer, text: &str, font_size: u32, width: f64) -> RgbImage {
    let side = SIDE as u32;
    let paper = RgbImage { width: side, height: side, pixels: vec![u8::MAX; SIDE * SIDE * 3] };
    let area = Area::new(LEFT, TOP, width, BOX_HEIGHT);
    let item = Item {
        id: ItemId(1),
        note: NoteId(1),
        style: Style { color: StrokeColor::Black, font_size, ..Style::default() },
        shape: Shape::Text(TextBox { area, text: text.to_owned() }),
    };
    renderer.draw_on_picture(&paper, [&item])
}

fn has_ink(picture: &RgbImage, x: usize, y: usize) -> bool {
    picture.pixels[(y * SIDE + x) * 3] < 128
}

/// The lower edge of every line of letters that do not reach below their line.
fn line_ends(picture: &RgbImage) -> Vec<f64> {
    let is_written = |y: usize| (0..SIDE).any(|x| has_ink(picture, x, y));
    (1..SIDE).filter(|y| is_written(y - 1) && !is_written(*y)).map(|y| y as f64).collect()
}

#[cfg(windows)]
fn ink_width(picture: &RgbImage) -> f64 {
    let columns: Vec<_> = (0..SIDE).filter(|x| (0..SIDE).any(|y| has_ink(picture, *x, y))).collect();
    (columns[columns.len() - 1] + 1 - columns[0]) as f64
}
