//! Draws items into pixels: with the same code for the window and for the saved pictures.

mod shapes;
mod text;

use tiny_skia::{IntSize, Pixmap, PixmapMut, Transform};
use tool_core::screen::RgbImage;

use crate::geometry::{Area, Point};
use crate::item::{Item, Shape};

pub use text::{BrokenText, NARROWEST_BOX, TextPainter, text_format};

/// Which part of the picture a buffer of pixels shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The point of the picture in the top left corner of the buffer.
    pub origin: Point,
    /// Buffer pixels per picture pixel.
    pub scale: f64,
}

impl View {
    /// The picture at its own size: the view of every saved picture.
    pub const WHOLE_PICTURE: Self = Self { origin: Point::new(0.0, 0.0), scale: 1.0 };

    pub fn to_buffer(self, point: Point) -> Point {
        Point::new((point.x - self.origin.x) * self.scale, (point.y - self.origin.y) * self.scale)
    }

    pub fn area_to_buffer(self, area: Area) -> Area {
        let Point { x, y } = self.to_buffer(area.top_left());
        Area::new(x, y, area.width * self.scale, area.height * self.scale)
    }

    fn transform(self) -> Transform {
        let offset = self.to_buffer(Point::default());
        let scale = self.scale as f32;
        Transform::from_row(scale, 0.0, 0.0, scale, offset.x as f32, offset.y as f32)
    }
}

pub struct Renderer {
    text: TextPainter,
}

impl Renderer {
    pub fn new(text: TextPainter) -> Self {
        Self { text }
    }

    pub fn text(&mut self) -> &mut TextPainter {
        &mut self.text
    }

    /// Draws finished items, the first one at the bottom.
    pub fn draw<'items>(
        &mut self,
        items: impl IntoIterator<Item = &'items Item>,
        view: View,
        target: &mut PixmapMut<'_>,
    ) {
        self.text.forget_unused();
        for item in items {
            match &item.shape {
                Shape::Text(text) => self.text.draw(text, item.style, view, target),
                _ => shapes::draw(item, None, view, target),
            }
        }
    }

    /// The picture with the items on it, at its own size.
    pub fn draw_on_picture<'items>(
        &mut self,
        picture: &RgbImage,
        items: impl IntoIterator<Item = &'items Item>,
    ) -> RgbImage {
        let mut pixels = with_alpha(picture);
        self.draw(items, View::WHOLE_PICTURE, &mut pixels.as_mut());
        without_alpha(&pixels)
    }

    /// Draws an item that is not finished yet. A text has nothing to show at this point.
    pub fn draw_draft(&self, item: &Item, view: View, target: &mut PixmapMut<'_>) {
        shapes::draw(item, shapes::draft_dashes(), view, target);
    }

    /// The part of the picture that the item covers, with the width of its strokes and its arrow head.
    /// A text can be longer than its box.
    pub fn covered_area(&mut self, item: &Item) -> Area {
        match &item.shape {
            Shape::Text(text) => self.text.covered_area(text, item.style),
            _ => shapes::covered_area(item),
        }
    }
}

fn with_alpha(picture: &RgbImage) -> Pixmap {
    let (colors, _) = picture.pixels.as_chunks();
    let pixels = colors.iter().flat_map(|&[red, green, blue]| [red, green, blue, u8::MAX]).collect();
    let size = IntSize::from_wh(picture.width, picture.height).expect("a picture is not empty");
    Pixmap::from_vec(pixels, size).expect("a picture has all of its pixels")
}

/// Only for buffers without transparent places.
fn without_alpha(pixels: &Pixmap) -> RgbImage {
    let (colors, _) = pixels.data().as_chunks();
    let rgb = colors.iter().flat_map(|&[red, green, blue, _]| [red, green, blue]).collect();
    RgbImage { width: pixels.width(), height: pixels.height(), pixels: rgb }
}
