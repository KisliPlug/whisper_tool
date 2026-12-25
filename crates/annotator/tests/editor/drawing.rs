//! Shapes on the saved picture. They look like the ones in the window.

use tiny_skia::{Color, Pixmap};
use tool_annotator::color::StrokeColor;
use tool_annotator::geometry::{Area, Point};
use tool_annotator::item::{Item, ItemId, NoteId, Segment, Shape, Style};
use tool_annotator::render::View;
use tool_core::screen::RgbImage;

use crate::pictures::renderer;

const SIDE: u32 = 200;

#[test]
fn a_rectangle_has_sharp_corners() {
    let picture = drawn(&[item(Shape::Rectangle(Area::new(50.0, 50.0, 100.0, 80.0)), StrokeColor::Red, 10)]);
    // Half of the stroke lies outside of the edge.
    assert_eq!([(45, 45), (45, 90), (54, 90)].map(|place| color_at(&picture, place)), [RED; 3]);
    assert_eq!([(44, 44), (44, 90), (55, 90)].map(|place| color_at(&picture, place)), [WHITE; 3]);
}

#[test]
fn an_arrow_has_a_large_head() {
    let shaft = Segment { start: Point::new(40.0, 100.0), end: Point::new(140.0, 100.0) };
    let picture = drawn(&[item(Shape::Arrow(shaft), StrokeColor::Red, 4)]);
    // The head begins 32 pixels before the end of the shaft, is 24 wide there, and ends 4 behind it.
    assert_eq!([(110, 110), (110, 90)].map(|place| color_at(&picture, place)), [RED; 2]);
    assert_eq!([(105, 104), (110, 114), (146, 100)].map(|place| color_at(&picture, place)), [WHITE; 3]);
    // The tip is too thin to fill a pixel.
    assert_ne!(color_at(&picture, (142, 100)), WHITE);
}

#[test]
fn a_later_item_covers_an_earlier_one() {
    let line = |start: (f64, f64), end: (f64, f64)| {
        Shape::Line(Segment { start: Point::new(start.0, start.1), end: Point::new(end.0, end.1) })
    };
    let across = item(line((20.0, 100.0), (180.0, 100.0)), StrokeColor::Red, 10);
    let down = item(line((100.0, 20.0), (100.0, 180.0)), StrokeColor::Black, 10);
    let picture = drawn(&[across, down]);
    assert_eq!([color_at(&picture, (50, 100)), color_at(&picture, (100, 100))], [RED, BLACK]);
}

#[test]
fn an_unfinished_item_is_dashed() {
    let line = Segment { start: Point::new(10.0, 100.0), end: Point::new(190.0, 100.0) };
    let mut pixels = Pixmap::new(SIDE, SIDE).expect("the size is not zero");
    let line = item(Shape::Line(line), StrokeColor::Red, 2);
    renderer().draw_draft(&line, View::WHOLE_PICTURE, &mut pixels.as_mut());
    let is_empty = |x: u32| pixels.pixel(x, 100).is_none_or(|pixel| pixel.alpha() == 0);
    // Eight pixels with ink, then six without. The round ends of the dashes take one on each side.
    assert_eq!([12, 21, 26, 35].map(is_empty), [false, true, false, true]);
}

#[test]
fn a_part_of_the_picture_can_be_drawn_larger() {
    let square = item(Shape::Rectangle(Area::new(50.0, 50.0, 20.0, 20.0)), StrokeColor::Red, 2);
    let mut pixels = Pixmap::new(SIDE, SIDE).expect("the size is not zero");
    pixels.fill(Color::WHITE);
    let view = View { origin: Point::new(40.0, 40.0), scale: 3.0 };
    renderer().draw([&square], view, &mut pixels.as_mut());
    let is_red = |x: u32, y: u32| pixels.pixel(x, y).is_some_and(|pixel| pixel.green() < 100);
    assert_eq!([is_red(30, 60), is_red(90, 60), is_red(60, 60)], [true, true, false]);
}

const RED: [u8; 3] = StrokeColor::Red.rgb();
const BLACK: [u8; 3] = StrokeColor::Black.rgb();
const WHITE: [u8; 3] = [u8::MAX; 3];

fn item(shape: Shape, color: StrokeColor, width: u32) -> Item {
    Item { id: ItemId(1), note: NoteId(1), style: Style { color, width, ..Style::default() }, shape }
}

/// The items on white paper.
fn drawn(items: &[Item]) -> RgbImage {
    let paper = RgbImage { width: SIDE, height: SIDE, pixels: vec![u8::MAX; (SIDE * SIDE * 3) as usize] };
    renderer().draw_on_picture(&paper, items)
}

fn color_at(picture: &RgbImage, (x, y): (u32, u32)) -> [u8; 3] {
    let start = ((y * SIDE + x) * 3) as usize;
    [picture.pixels[start], picture.pixels[start + 1], picture.pixels[start + 2]]
}
