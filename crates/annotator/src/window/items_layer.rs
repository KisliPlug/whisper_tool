//! The items as one picture above the screenshot.
//!
//! They are drawn by the code that also draws them into the saved pictures. A drag changes a small part of a
//! large window, so only the part around the changed items is drawn again.

use std::mem;

use eframe::egui::{Color32, ColorImage, Context, Rect, Shape, TextureHandle, TextureOptions, pos2, vec2};
use tiny_skia::Pixmap;

use super::view::PictureView;
use crate::editor::Editor;
use crate::geometry::{Area, Offset, Point};
use crate::item::Item;
use crate::render::{Renderer, View};

#[derive(Default)]
pub(super) struct ItemsLayer {
    /// `None` while there is nothing to show.
    texture: Option<(LayerWindow, TextureHandle)>,
    /// What the texture shows.
    drawings: Vec<Drawing>,
}

/// The visible part of the stage, in pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LayerWindow {
    left: f32,
    top: f32,
    width: usize,
    height: usize,
    view: View,
}

#[derive(Clone, Debug)]
struct Drawing {
    item: Item,
    is_draft: bool,
    /// In picture pixels.
    covers: Area,
}

/// A part of the layer, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl ItemsLayer {
    /// The finished items of the active note, and the one that is being drawn.
    pub(super) fn show(
        &mut self,
        context: &Context,
        (visible, view): (Rect, PictureView),
        editor: &Editor,
        renderer: &mut Renderer,
    ) -> Shape {
        let changed = self.take_over(editor, renderer);
        if self.drawings.is_empty() {
            self.texture = None;
            return Shape::Noop;
        }
        let pixels_per_point = context.pixels_per_point();
        let window = LayerWindow::new(visible, view, pixels_per_point);
        let shown = self.texture.take().filter(|(shown, _)| *shown == window);
        let texture = if let Some((_, mut texture)) = shown {
            if let Some(part) = changed.and_then(|changed| window.part(changed)) {
                let image = draw(&self.drawings, window.view_of(part), part, renderer);
                texture.set_partial([part.left, part.top], image, TextureOptions::NEAREST);
            }
            texture
        } else {
            let image = draw(&self.drawings, window.view, window.whole(), renderer);
            context.load_texture("items", image, TextureOptions::NEAREST)
        };
        let whole_texture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let shape = Shape::image(texture.id(), window.place(pixels_per_point), whole_texture, Color32::WHITE);
        self.texture = Some((window, texture));
        shape
    }

    /// Returns the area of the picture that looks different now.
    fn take_over(&mut self, editor: &Editor, renderer: &mut Renderer) -> Option<Area> {
        let draft = editor.draft();
        let finished = editor.document().active_items().map(|item| (item, false));
        let mut changed = Vec::new();
        let mut count = 0;
        for (item, is_draft) in finished.chain(draft.iter().map(|item| (item, true))) {
            let shown = self.drawings.get_mut(count);
            count += 1;
            if shown.as_ref().is_some_and(|shown| shown.item == *item && shown.is_draft == is_draft) {
                continue;
            }
            let drawing = Drawing { item: item.clone(), is_draft, covers: renderer.covered_area(item) };
            changed.push(drawing.covers);
            match shown {
                Some(shown) => changed.push(mem::replace(shown, drawing).covers),
                None => self.drawings.push(drawing),
            }
        }
        changed.extend(self.drawings.drain(count..).map(|drawing| drawing.covers));
        Area::enclosing(changed.into_iter())
    }
}

/// `view` belongs to the part, not to the whole layer.
fn draw(drawings: &[Drawing], view: View, part: Part, renderer: &mut Renderer) -> ColorImage {
    let mut pixels =
        Pixmap::new(part.width as u32, part.height as u32).expect("a part of the layer is not empty");
    let (width, height) = (part.width as f64 / view.scale, part.height as f64 / view.scale);
    let area = Area::new(view.origin.x, view.origin.y, width, height);
    let visible = drawings.iter().filter(|drawing| drawing.covers.touches(area));
    let (drafts, finished): (Vec<_>, Vec<_>) = visible.partition(|drawing| drawing.is_draft);
    renderer.draw(finished.iter().map(|drawing| &drawing.item), view, &mut pixels.as_mut());
    for draft in drafts {
        renderer.draw_draft(&draft.item, view, &mut pixels.as_mut());
    }
    ColorImage::from_rgba_premultiplied([part.width, part.height], pixels.data())
}

impl LayerWindow {
    fn new(visible: Rect, view: PictureView, pixels_per_point: f32) -> Self {
        let [left, top] = [visible.left(), visible.top()].map(|side| (side * pixels_per_point).floor());
        let [right, bottom] =
            [visible.right(), visible.bottom()].map(|side| (side * pixels_per_point).ceil());
        let scale = view.scale * f64::from(pixels_per_point);
        // The picture starts at a whole pixel. Points of the window are too coarse to say so.
        let picture = (view.place.min.to_vec2() * pixels_per_point).round();
        let origin = Point::new(f64::from(left - picture.x) / scale, f64::from(top - picture.y) / scale);
        Self {
            left,
            top,
            width: (right - left).max(1.0) as usize,
            height: (bottom - top).max(1.0) as usize,
            view: View { origin, scale },
        }
    }

    fn whole(self) -> Part {
        Part { left: 0, top: 0, width: self.width, height: self.height }
    }

    /// Whole pixels around an area of the picture. `None` when nothing of it is visible.
    fn part(self, area: Area) -> Option<Part> {
        let area = self.view.area_to_buffer(area);
        let limited = |value: f64, size: usize| value.clamp(0.0, size as f64) as usize;
        let left = limited(area.x.floor(), self.width);
        let top = limited(area.y.floor(), self.height);
        let right = limited(area.right().ceil(), self.width);
        let bottom = limited(area.bottom().ceil(), self.height);
        (left < right && top < bottom).then(|| Part { left, top, width: right - left, height: bottom - top })
    }

    fn view_of(self, part: Part) -> View {
        let View { origin, scale } = self.view;
        let offset = Offset { x: part.left as f64 / scale, y: part.top as f64 / scale };
        View { origin: origin.moved_by(offset), scale }
    }

    /// In points of the window.
    fn place(self, pixels_per_point: f32) -> Rect {
        let corner = pos2(self.left, self.top) / pixels_per_point;
        Rect::from_min_size(corner, vec2(self.width as f32, self.height as f32) / pixels_per_point)
    }
}
