//! The part of the window that shows the picture with everything on it, and scrolls.

use eframe::egui::containers::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use eframe::egui::{
    Color32, CursorIcon, Margin, Pos2, Rect, ScrollArea, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, Vec2,
    vec2,
};
use tool_core::screen::RgbImage;

use super::items_layer::ItemsLayer;
use super::layout::StageLayout;
use super::picture::Picture;
use super::theme::{WHITE, shadow, shadow_shape, translucent};
use super::view::{PictureView, StageView};
use super::{marks, text_fields};
use crate::editor::{Editor, Focus};
use crate::item::{Reach, Shape as ItemShape};
use crate::render::Renderer;
use crate::shortcuts::Movement;
use crate::tool::Tool;
use crate::workspace::Workspace;
use crate::zoom::Zoom;

const SHADOW: Shadow = shadow(6, 28, translucent(Color32::BLACK, 55));
/// Dark pictures would have no edge without it.
const EDGE: Color32 = translucent(WHITE, 13);

pub(super) struct Stage {
    picture: Picture,
    items: ItemsLayer,
    scroll: Vec2,
    /// This place of the window shows the same part of the picture when the zoom changes. Without one, the
    /// middle of the view does.
    zoom_center: Option<Pos2>,
    /// `None` until something has been shown.
    shown: Option<StageView>,
}

impl Stage {
    pub(super) fn new(picture: Picture) -> Self {
        Self { picture, items: ItemsLayer::default(), scroll: Vec2::ZERO, zoom_center: None, shown: None }
    }

    pub(super) fn screenshot(&self) -> &RgbImage {
        self.picture.content()
    }

    /// Width and height in pixels.
    pub(super) fn picture_size(&self) -> (f64, f64) {
        self.picture.size()
    }

    pub(super) fn scroll_to(&mut self, scroll: Vec2) {
        self.scroll = scroll;
    }

    pub(super) fn scroll(&mut self, movement: Movement) {
        if let Some(view) = &self.shown {
            self.scroll = StageView { scroll: self.scroll, ..*view }.scroll_after(movement);
        }
    }

    /// Call it when the zoom changes at this place of the window.
    pub(super) fn zoom_at(&mut self, position: Pos2) {
        self.zoom_center = Some(position);
    }

    /// Shows the picture in this part of the window. Returns the text fields as well.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        workspace: &mut Workspace,
        renderer: &mut Renderer,
    ) -> (StageView, Vec<(Focus, Rect)>) {
        let pixels_per_point = ui.pixels_per_point();
        let view = self.next_view(ui.max_rect(), &mut workspace.zoom, pixels_per_point);
        self.picture.prepare(ui.ctx(), view.picture.scale * f64::from(pixels_per_point));
        workspace.editor.set_reach(Reach::at_scale(view.picture.scale));

        let StageLayout { scrolled, has_more, .. } = view.layout;
        let area = ScrollArea::new([has_more.0, has_more.1])
            .id_salt("stage")
            .auto_shrink(false)
            .content_margin(Margin::ZERO)
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .scroll_source(ScrollSource { drag: DragScroll::Never, ..ScrollSource::ALL })
            .scroll_offset(view.scroll);
        let output = area.show(ui, |ui| {
            let size = vec2(scrolled.0 as f32, scrolled.1 as f32);
            ui.allocate_rect(Rect::from_min_size(ui.max_rect().min, size), Sense::hover());
            self.show_content(ui, view.picture, &mut workspace.editor, renderer)
        });
        self.scroll = output.state.clamped_offset();
        self.shown = Some(view);
        (view, output.inner)
    }

    fn next_view(&mut self, stage: Rect, zoom: &mut Zoom, pixels_per_point: f32) -> StageView {
        let (picture, pixels) = (self.picture.size(), f64::from(pixels_per_point));
        let room = StageLayout::room_for_picture((stage.width().into(), stage.height().into()));
        *zoom = zoom.in_window(picture, (room.0 * pixels, room.1 * pixels));
        let scale = zoom.factor() / pixels;
        let zoom_center = self.zoom_center.take();
        let mut view = StageView::new(stage, picture, scale, self.scroll);
        if let Some(before) = self.shown.filter(|before| before.picture.scale != scale) {
            let center = zoom_center.unwrap_or(before.visible.center());
            view = StageView::new(stage, picture, scale, view.scroll_to_keep(center, &before));
        }
        view.on_whole_pixels(pixels_per_point)
    }

    /// From the bottom to the top.
    fn show_content(
        &mut self,
        ui: &mut Ui,
        view: PictureView,
        editor: &mut Editor,
        renderer: &mut Renderer,
    ) -> Vec<(Focus, Rect)> {
        let painter = ui.painter().clone();
        let background = ui.interact(ui.clip_rect(), ui.scope_id().with("background"), Sense::DRAG);
        painter.add(shadow_shape(SHADOW, view.place, 0));
        self.picture.paint(&painter, view);
        painter.rect_stroke(view.place, 0, Stroke::new(1.0, EDGE), StrokeKind::Outside);
        if editor.grid().snapping {
            marks::paint_grid(&painter, view, editor.grid(), self.picture.size());
        }
        // The text fields come first, because they change the texts. The items still belong below them.
        let items = painter.add(Shape::Noop);
        paint_hint_of_draft(ui, view, editor);
        let fields = text_fields::show(ui, view, editor, renderer.text());
        painter.set(items, self.items.show(ui.ctx(), (ui.clip_rect(), view), editor, renderer));
        marks::paint_selection(&painter, view, editor);
        if let Some(area) = editor.marquee() {
            marks::paint_marquee(&painter, view, area);
        }
        let started_at = ui.input(|input| input.pointer.press_origin());
        let position = if background.dragged() { started_at } else { background.hover_pos() };
        if position.is_some_and(|position| view.place.contains(position)) {
            ui.set_cursor_icon(cursor(editor.tool()));
        }
        fields
    }
}

fn paint_hint_of_draft(ui: &Ui, view: PictureView, editor: &Editor) {
    let Some(draft) = editor.draft() else { return };
    if let ItemShape::Text(text) = &draft.shape {
        text_fields::paint_hint(ui, view, draft.style, text);
    }
}

fn cursor(tool: Tool) -> CursorIcon {
    match tool {
        Tool::Select => CursorIcon::Default,
        Tool::Text => CursorIcon::Text,
        _ => CursorIcon::Crosshair,
    }
}
