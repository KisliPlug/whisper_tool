//! The window: shows the workspace, and hands keys, mouse and typed text to it.

mod app_icon;
mod button;
mod convert;
mod events;
mod focus;
pub mod fonts;
mod icons;
mod items_layer;
pub mod layout;
mod marks;
mod opening;
mod options;
mod panel;
mod picture;
mod pointer;
mod rehearsal;
mod scene;
mod sliders;
mod stage;
mod status_bar;
mod text_fields;
mod theme;
mod tool_column;
mod view;
mod wheel;

use std::mem;

use eframe::egui::{
    self, Context, CursorIcon, Event, RawInput, Rect, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2,
};
use tool_core::screen::{EditorOutcome, RgbImage};

use crate::editor::Setting;
use crate::export::export;
use crate::render::{Renderer, TextPainter};
use crate::workspace::Workspace;
use fonts::FontSet;
use layout::WindowLayout;
use panel::{Panel, Request};
use picture::Picture;
use pointer::Pointer;
use scene::{Scene, Target};
use stage::Stage;

pub use opening::run;

/// Takes what the user saved. The window shows an error and stays open.
pub type Deliver<'a> = Box<dyn FnMut(&EditorOutcome) -> Result<(), String> + 'a>;

pub struct EditorWindow<'a> {
    workspace: Workspace,
    stage: Stage,
    panel: Panel,
    renderer: Renderer,
    pointer: Pointer,
    /// `None` until something has been shown.
    scene: Option<Scene>,
    request: Option<Request>,
    /// The slider that the arrow keys move, until the user presses something else with the mouse.
    used_slider: Option<Setting>,
    /// The user has pressed `Tab` in a text field.
    ends_typing: bool,
    failure: Option<String>,
    /// Something was saved, or the user has given up. The system still has to close the window.
    is_done: bool,
    deliver: Deliver<'a>,
}

impl<'a> EditorWindow<'a> {
    pub fn new(context: &Context, fonts: &FontSet, screenshot: RgbImage, deliver: Deliver<'a>) -> Self {
        options::apply(context, fonts);
        let text_painter = TextPainter::new(fonts.definitions.clone(), fonts.fallbacks.clone());
        Self {
            workspace: Workspace::default(),
            stage: Stage::new(Picture::new(screenshot)),
            panel: Panel::default(),
            renderer: Renderer::new(text_painter),
            pointer: Pointer::default(),
            scene: None,
            request: None,
            used_slider: None,
            ends_typing: false,
            failure: None,
            is_done: false,
            deliver,
        }
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// One frame: first what the user did, then what it looks like now.
    pub fn show(&mut self, ui: &mut Ui) {
        self.handle_events(ui);
        if let Some(scroll) = self.pointer.take_scroll() {
            self.stage.scroll_to(scroll);
        }
        if matches!(self.target(ui), Some(Target::Wheel(_))) {
            // The mouse wheel would scroll what lies below.
            ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        }
        focus::give(ui.ctx(), &self.workspace.editor);
        let scene = self.show_everything(ui);
        if self.pointer.is_pulling_view() {
            ui.set_cursor_icon(CursorIcon::Grabbing);
        }
        self.scene = Some(scene);
        if mem::take(&mut self.ends_typing) {
            self.workspace.editor.leave_field();
        }
        if let Some(request) = self.request.take() {
            self.answer(ui.ctx(), request);
        }
        if !focus::is_right(ui.ctx(), &self.workspace.editor) {
            ui.request_repaint();
        }
    }

    /// From the bottom to the top.
    fn show_everything(&mut self, ui: &mut Ui) -> Scene {
        let notes = self.workspace.editor.document().notes().len();
        let mut layout = WindowLayout::new(convert::area(ui.max_rect()), notes);
        if let Some(failure) = &self.failure {
            let height = f64::from(show_failure(ui, convert::rect(layout.stage), failure));
            let stage = layout.stage;
            layout.stage = stage.part((0.0, height), (stage.width, stage.height - height));
        }
        let mut stage = part(ui, "stage", convert::rect(layout.stage));
        let (view, mut fields) = self.stage.show(&mut stage, &mut self.workspace, &mut self.renderer);
        self.renderer.text().forget_unused();

        let status_bar = part(ui, "status bar", convert::rect(layout.status_bar.whole));
        status_bar::show(&status_bar, layout.status_bar, self.stage.picture_size(), &mut self.workspace);
        let tool_column = part(ui, "tool column", convert::rect(layout.tools.whole));
        tool_column::show(&tool_column, layout.tools, &mut self.workspace);
        let mut panel = part(ui, "panel", convert::rect(layout.panel.whole));
        let panel = self.panel.show(&mut panel, &layout.panel, &mut self.workspace.editor, self.used_slider);
        self.request = self.request.take().or(panel.request);
        fields.extend(panel.fields);
        let wheel = part(ui, "wheel", convert::rect(layout.whole));
        let held = wheel::show(&wheel, &layout, &mut self.workspace, self.used_slider).or(panel.held);
        if held.is_some() {
            self.used_slider = held;
        } else {
            self.workspace.editor.finish_adjusting();
        }
        Scene { layout, view, fields }
    }

    /// What lies below the pointer.
    fn target(&self, ui: &Ui) -> Option<Target> {
        let position = ui.input(|input| input.pointer.latest_pos())?;
        Some(self.scene.as_ref()?.at(position, &self.workspace))
    }

    fn answer(&mut self, context: &Context, request: Request) {
        // The window stays for some frames after the first answer.
        if self.is_done {
            return;
        }
        if let Request::Save(save_as) = request {
            let document = self.workspace.editor.document();
            let outcome = export(save_as, document, self.stage.screenshot(), &mut self.renderer);
            if let Err(reason) = (self.deliver)(&outcome) {
                self.failure = Some(format!("Nothing was saved: {reason}"));
                context.request_repaint();
                return;
            }
        }
        self.is_done = true;
        context.send_viewport_cmd(ViewportCommand::Close);
    }
}

impl eframe::App for EditorWindow<'_> {
    fn raw_input_hook(&mut self, context: &Context, input: &mut RawInput) {
        options::fit_into_window(context, input);
        input.events.retain(|event| !self.take_early(event));
        if input.events.contains(&Event::WindowFocused(false)) {
            // Another window gets the release. The toolkit lets go of a slider when the pointer is gone.
            input.events.push(Event::PointerGone);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::STAGE.to_normalized_gamma_f32()
    }
}

/// A part of the window. Names in it are its own, and it paints nothing outside of its place.
fn part(ui: &mut Ui, name: &str, place: Rect) -> Ui {
    let mut part = ui.new_child(UiBuilder::new().id_salt(name).max_rect(place));
    part.shrink_clip_rect(place);
    part
}

/// A strip above the picture. Returns its height.
fn show_failure(ui: &Ui, stage: Rect, failure: &str) -> f32 {
    const PADDING: Vec2 = vec2(14.0, 9.0);
    let look = theme::FAILURE;
    let width = stage.width() - 2.0 * PADDING.x;
    let text = ui.painter().layout(failure.to_owned(), theme::font(14.0), look.text, width);
    let height = text.size().y + 2.0 * PADDING.y;
    ui.painter().rect_filled(stage.with_max_y(stage.top() + height), 0, look.background);
    ui.painter().galley(pos2(stage.left(), stage.top()) + PADDING, text, look.text);
    height
}
