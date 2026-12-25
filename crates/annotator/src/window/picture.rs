//! The screenshot on the graphics card.

use eframe::egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureFilter, TextureHandle, TextureOptions, pos2, vec2,
};
use tool_core::screen::RgbImage;

use super::view::PictureView;

/// Smooth when it is shown smaller or larger. At its own size every pixel stays as it is.
const SMOOTH: TextureOptions = TextureOptions::LINEAR;
/// For a picture that is shown much smaller. Closer to its own size this would blur small letters.
const SMALL: TextureOptions = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));

/// Graphics cards have a limit for the size of a texture, so a large picture consists of several tiles.
pub(super) struct Picture {
    content: RgbImage,
    options: TextureOptions,
    /// Empty until the picture is needed.
    tiles: Vec<Tile>,
}

struct Tile {
    /// In picture pixels.
    place: Rect,
    texture: TextureHandle,
}

impl Picture {
    pub(super) fn new(content: RgbImage) -> Self {
        Self { content, options: SMOOTH, tiles: Vec::new() }
    }

    pub(super) fn content(&self) -> &RgbImage {
        &self.content
    }

    /// Width and height in pixels.
    pub(super) fn size(&self) -> (f64, f64) {
        (self.content.width.into(), self.content.height.into())
    }

    /// Call it before painting. `scale` is in pixels of the screen per picture pixel.
    pub(super) fn prepare(&mut self, context: &Context, scale: f64) {
        let options = if scale < 0.5 { SMALL } else { SMOOTH };
        if self.tiles.is_empty() || self.options != options {
            self.options = options;
            self.tiles = load(context, &self.content, options);
        }
    }

    pub(super) fn paint(&self, painter: &Painter, view: PictureView) {
        let whole_texture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let scale = view.scale as f32;
        for tile in &self.tiles {
            let place = Rect::from_min_size(
                view.place.min + tile.place.min.to_vec2() * scale,
                tile.place.size() * scale,
            );
            painter.image(tile.texture.id(), place, whole_texture, Color32::WHITE);
        }
    }
}

fn load(context: &Context, picture: &RgbImage, options: TextureOptions) -> Vec<Tile> {
    let largest_side = context.input(|input| input.max_texture_side);
    let corners = |length: u32| (0..length as usize).step_by(largest_side);
    let tile = |left: usize, top: usize| {
        let image = cut_out(picture, [left, top], largest_side);
        let size = vec2(image.width() as f32, image.height() as f32);
        let texture = context.load_texture("screenshot", image, options);
        Tile { place: Rect::from_min_size(pos2(left as f32, top as f32), size), texture }
    };
    corners(picture.height)
        .flat_map(|top| corners(picture.width).map(move |left| (left, top)))
        .map(|(left, top)| tile(left, top))
        .collect()
}

fn cut_out(picture: &RgbImage, [left, top]: [usize; 2], largest_side: usize) -> ColorImage {
    let (picture_width, picture_height) = (picture.width as usize, picture.height as usize);
    let width = largest_side.min(picture_width - left);
    let height = largest_side.min(picture_height - top);
    let rows = picture.pixels.chunks_exact(picture_width * 3).skip(top).take(height);
    let pixels = rows.flat_map(|row| {
        let (pixels, _) = row[left * 3..(left + width) * 3].as_chunks::<3>();
        pixels.iter().map(|&[red, green, blue]| Color32::from_rgb(red, green, blue))
    });
    ColorImage::new([width, height], pixels.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_cut_into_tiles() {
        let context = Context::default();
        let picture = RgbImage { width: 5, height: 3, pixels: (0..45).collect() };
        let tile = cut_out(&picture, [4, 2], 2);
        assert_eq!(tile.resolution(), [1, 1]);
        assert_eq!(tile.pixels(), [Color32::from_rgb(42, 43, 44)]);
        let tile = cut_out(&picture, [2, 0], 2);
        assert_eq!(tile.resolution(), [2, 2]);
        assert_eq!(tile.pixels()[2], Color32::from_rgb(21, 22, 23));
        assert_eq!(load(&context, &picture, SMOOTH).len(), 1);
    }
}
