//! Somebody in front of the window: uses mouse and keyboard, and sees what is shown. No screen is needed.

use std::time::Duration;
use std::{iter, mem};

use eframe::App as _;
use eframe::egui::epaint::ClippedShape;
use eframe::egui::{
    Context, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand, PointerButton, Pos2,
    RawInput, Rect, Shape, TouchPhase, Vec2, ViewportCommand, ViewportId, ViewportInfo, pos2, vec2,
};
use tool_annotator::editor::Editor;
use tool_annotator::geometry::{Area, Point};
use tool_annotator::item::{Item, Shape as ItemShape};
use tool_annotator::window::fonts::FontSet;
use tool_annotator::window::layout::{WheelLayout, WindowLayout};
use tool_annotator::window::{Deliver, EditorWindow};
use tool_annotator::workspace::Workspace;
use tool_core::screen::RgbImage;

pub(crate) const CONTROL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
pub(crate) const CONTROL_SHIFT: Modifiers = Modifiers { shift: true, ..CONTROL };

/// Larger than the usual window.
pub(crate) const PICTURE: (u32, u32) = (1200, 900);
/// Where a [`User`] sees the corner of the picture at first.
const PICTURE_CORNER: Pos2 = pos2(74.0, 18.0);

/// The place in the window as long as the user neither scrolls nor zooms.
pub(crate) fn on_picture(x: f32, y: f32) -> Pos2 {
    PICTURE_CORNER + vec2(x, y)
}

pub(crate) fn middle(area: Area) -> Pos2 {
    place(area.center())
}

pub(crate) fn place(point: Point) -> Pos2 {
    pos2(point.x as f32, point.y as f32)
}

/// The room that the system gives to the window.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    /// In points of the system.
    pub(crate) size: Vec2,
    pub(crate) pixels_per_point: f32,
}

impl Default for Room {
    fn default() -> Self {
        Self { size: vec2(1084.0, 721.0), pixels_per_point: 1.0 }
    }
}

pub(crate) struct User<'a> {
    context: Context,
    window: EditorWindow<'a>,
    room: Room,
    /// What the last frame shows.
    shapes: Vec<ClippedShape>,
    next_frame_in: Duration,
    /// Everything the window has asked of the system so far.
    commands: Vec<ViewportCommand>,
    copied: Option<String>,
}

impl<'a> User<'a> {
    /// Looks at the top left part of the picture in its own size.
    pub(crate) fn new(deliver: Deliver<'a>) -> Self {
        let mut user = Self::open(PICTURE, Room::default(), deliver);
        user.look_at_the_corner();
        user
    }

    pub(crate) fn who_never_saves() -> Self {
        Self::new(refuse_to_save())
    }

    /// Never saves either, and sees the window as it opens.
    pub(crate) fn who_opens(picture: (u32, u32), room: Room) -> Self {
        Self::open(picture, room, refuse_to_save())
    }

    fn open((width, height): (u32, u32), room: Room, deliver: Deliver<'a>) -> Self {
        let context = Context::default();
        let pixels = vec![200; (width * height * 3) as usize];
        let picture = RgbImage { width, height, pixels };
        let window = EditorWindow::new(&context, &FontSet::load(), picture, deliver);
        let mut user = Self {
            context,
            window,
            room,
            shapes: Vec::new(),
            next_frame_in: Duration::ZERO,
            commands: Vec::new(),
            copied: None,
        };
        user.wait();
        user
    }

    /// Goes to the top left part of the picture in its own size, see [`on_picture`].
    pub(crate) fn look_at_the_corner(&mut self) {
        self.press_with(CONTROL, Key::Num0);
        self.pull(on_picture(100.0, 100.0), on_picture(1000.0, 1000.0));
    }

    /// In points of the window.
    fn size(&self) -> Vec2 {
        self.room.size / self.context.zoom_factor()
    }

    /// Where the parts of the window are now.
    pub(crate) fn layout(&self) -> WindowLayout {
        let window = Area::new(0.0, 0.0, self.size().x.into(), self.size().y.into());
        WindowLayout::new(window, self.editor().document().notes().len())
    }

    pub(crate) fn wheel(&self) -> WheelLayout {
        self.layout().wheel(&self.workspace().wheel)
    }

    /// One frame without any input.
    pub(crate) fn wait(&mut self) {
        self.frame(Vec::new());
    }

    /// Without a clock the window takes every frame for the 60th part of a second.
    pub(crate) fn wait_a_second(&mut self) {
        for _ in 0..70 {
            self.wait();
        }
    }

    pub(crate) fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
    }

    pub(crate) fn press_with(&mut self, modifiers: Modifiers, key: Key) {
        self.frame(vec![key_event(key, modifiers, true)]);
        self.frame(vec![key_event(key, modifiers, false)]);
    }

    /// Letters come as a keyboard sends them: first the key, then the character.
    pub(crate) fn type_letters(&mut self, letters: &str) {
        for letter in letters.chars().map(String::from) {
            let key = Key::from_name(&letter.to_uppercase()).expect("there is a key for every letter");
            self.frame(vec![key_event(key, Modifiers::NONE, true), Event::Text(letter)]);
            self.frame(vec![key_event(key, Modifiers::NONE, false)]);
        }
    }

    /// The answer of the system to a request for the clipboard.
    pub(crate) fn receive_clipboard(&mut self, text: &str) {
        self.frame(vec![Event::Paste(text.to_owned())]);
    }

    pub(crate) fn click(&mut self, place: Pos2) {
        self.drag(place, place);
    }

    pub(crate) fn drag(&mut self, from: Pos2, to: Pos2) {
        self.hold(PointerButton::Primary, from);
        self.move_to(from.lerp(to, 0.5));
        self.move_to(to);
        self.let_go(PointerButton::Primary, to);
    }

    /// Drags with the middle button.
    pub(crate) fn pull(&mut self, from: Pos2, to: Pos2) {
        self.hold(PointerButton::Middle, from);
        self.move_to(to);
        self.let_go(PointerButton::Middle, to);
    }

    pub(crate) fn hold(&mut self, button: PointerButton, place: Pos2) {
        self.move_to(place);
        self.frame(vec![button_event(button, place, true)]);
    }

    pub(crate) fn move_to(&mut self, place: Pos2) {
        self.frame(vec![Event::PointerMoved(place)]);
    }

    pub(crate) fn let_go(&mut self, button: PointerButton, place: Pos2) {
        self.frame(vec![button_event(button, place, false)]);
    }

    pub(crate) fn go_to_another_window(&mut self) {
        self.frame(vec![Event::WindowFocused(false)]);
    }

    /// Turns the mouse wheel by one notch while `Ctrl` is held.
    pub(crate) fn zoom_at(&mut self, place: Pos2, notches: f32) {
        self.turn_wheel(place, notches, CONTROL);
    }

    /// Turns the mouse wheel, and waits until everything stands still again.
    pub(crate) fn scroll_at(&mut self, place: Pos2, notches: f32) {
        self.turn_wheel(place, notches, Modifiers::NONE);
        self.wait_a_second();
    }

    fn turn_wheel(&mut self, place: Pos2, notches: f32, modifiers: Modifiers) {
        self.move_to(place);
        self.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, notches),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers,
        }]);
    }

    pub(crate) fn sees(&self, text: &str) -> bool {
        self.place_of(text).is_some()
    }

    /// Where the text is in the window, without the parts that are cut off.
    pub(crate) fn place_of(&self, text: &str) -> Option<Rect> {
        self.shapes.iter().find_map(|clipped| {
            let place = place_in(&clipped.shape, text)?.intersect(clipped.clip_rect);
            place.is_positive().then_some(place)
        })
    }

    /// How much room the window has made for its letters.
    pub(crate) fn rows_of_letters(&self) -> usize {
        self.context.fonts(|fonts| fonts.font_image_resolution()[1])
    }

    pub(crate) fn has_closed_the_window(&self) -> bool {
        self.commands.contains(&ViewportCommand::Close)
    }

    pub(crate) fn has_asked_for_the_clipboard(&self) -> bool {
        self.commands.contains(&ViewportCommand::RequestPaste)
    }

    /// The text that went to the clipboard last.
    pub(crate) fn copied(&self) -> Option<&str> {
        self.copied.as_deref()
    }

    /// When the window wants to draw again although nothing happens.
    pub(crate) fn next_frame_in(&self) -> Duration {
        self.next_frame_in
    }

    pub(crate) fn workspace(&self) -> &Workspace {
        self.window.workspace()
    }

    pub(crate) fn editor(&self) -> &Editor {
        &self.workspace().editor
    }

    /// The item that was drawn last.
    pub(crate) fn item(&self) -> &Item {
        self.editor().document().items.last().expect("something was drawn")
    }

    /// What stands in the text that was drawn last.
    pub(crate) fn text(&self) -> &str {
        let ItemShape::Text(text) = &self.item().shape else {
            panic!("this is not a text: {:?}", self.item())
        };
        &text.text
    }

    fn frame(&mut self, events: Vec<Event>) {
        let native_pixels_per_point = Some(self.room.pixels_per_point);
        let viewport = ViewportInfo { native_pixels_per_point, ..ViewportInfo::default() };
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size())),
            viewports: iter::once((ViewportId::ROOT, viewport)).collect(),
            events,
            ..RawInput::default()
        };
        self.window.raw_input_hook(&self.context, &mut input);
        let mut output = self.context.run_ui(input, |ui| self.window.show(ui));
        let window = output.viewport_output.get_mut(&ViewportId::ROOT).expect("there is one window");
        self.next_frame_in = window.repaint_delay;
        self.commands.append(&mut window.commands);
        for command in mem::take(&mut output.platform_output.commands) {
            if let OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
        self.shapes = mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
    }
}

fn refuse_to_save<'a>() -> Deliver<'a> {
    Box::new(|_| panic!("nobody wanted to save"))
}

fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }
}

fn button_event(button: PointerButton, pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}

fn place_in(shape: &Shape, text: &str) -> Option<Rect> {
    match shape {
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| place_in(shape, text)),
        Shape::Text(shown) => shown.galley.text().contains(text).then(|| shown.visual_bounding_rect()),
        _ => None,
    }
}
