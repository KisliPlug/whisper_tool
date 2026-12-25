//! What the user does with keys and mouse, in the order in which it happened.

use std::mem;

use eframe::egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Ui, ViewportCommand};

use super::panel::Request;
use super::scene::Target;
use super::{EditorWindow, options, sliders, text_fields};
use crate::editor::Focus;
use crate::shortcuts::{self, Action, KeyPress, Movement, TextCommand};

impl EditorWindow<'_> {
    /// The text fields get what is left.
    pub(super) fn handle_events(&mut self, ui: &Ui) {
        let events = ui.input_mut(|input| mem::take(&mut input.events));
        let left: Vec<_> = events.into_iter().flat_map(|event| self.handle_event(ui, event)).collect();
        ui.input_mut(|input| input.events = left);
    }

    fn handle_event(&mut self, ui: &Ui, event: Event) -> Vec<Event> {
        match event {
            Event::Key { key, physical_key, pressed: true, repeat, modifiers } => {
                let press = KeyPress { key, place: physical_key, modifiers, repeated: repeat };
                match shortcuts::action(press, self.workspace.editor.focus()) {
                    None => return vec![event],
                    Some(Action::Run(command)) => self.workspace.run(command),
                    Some(Action::Save(save_as)) => self.request = Some(Request::Save(save_as)),
                    Some(Action::Text(command)) => return self.text_events(ui, command, modifiers),
                    Some(Action::Move(movement)) => self.move_with_key(movement),
                    Some(Action::Nothing) => {}
                }
                Vec::new()
            }
            Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.ctrl => {
                self.zoom(ui, unit, delta.y);
                Vec::new()
            }
            _ => {
                if matches!(event, Event::PointerButton { pressed: true, .. }) {
                    self.used_slider = None;
                }
                if let Some(scene) = &self.scene {
                    self.pointer.handle(&event, scene, &mut self.workspace);
                }
                vec![event]
            }
        }
    }

    fn move_with_key(&mut self, movement: Movement) {
        let Some(setting) = self.used_slider else {
            self.stage.scroll(movement);
            return;
        };
        let editor = &mut self.workspace.editor;
        editor.set(setting, sliders::value_after(movement, setting, editor.value_of(setting)));
    }

    /// The wheel of the mouse zooms the picture under the pointer.
    fn zoom(&mut self, ui: &Ui, unit: MouseWheelUnit, delta: f32) {
        let Some(position) = ui.input(|input| input.pointer.latest_pos()) else { return };
        if !self.target(ui).is_some_and(Target::is_on_stage) {
            return;
        }
        let notches = match unit {
            MouseWheelUnit::Point => delta / options::POINTS_PER_NOTCH,
            MouseWheelUnit::Line | MouseWheelUnit::Page => delta,
        };
        self.workspace.zoom = self.workspace.zoom.turned(notches.clamp(-1.0, 1.0).into());
        self.stage.zoom_at(position);
    }

    /// Text fields know these keys as events of their own, or not at all.
    fn text_events(&self, ui: &Ui, command: TextCommand, modifiers: Modifiers) -> Vec<Event> {
        let lines = |key| {
            let event = Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            vec![event; self.lines_of_field(ui)]
        };
        match command {
            TextCommand::Copy => vec![Event::Copy],
            TextCommand::Cut => vec![Event::Cut],
            // The text comes with the next frame.
            TextCommand::Paste => {
                ui.send_viewport_cmd(ViewportCommand::RequestPaste);
                Vec::new()
            }
            TextCommand::PageUp => lines(Key::ArrowUp),
            TextCommand::PageDown => lines(Key::ArrowDown),
        }
    }

    /// How many lines can be seen in the text field that has the focus.
    fn lines_of_field(&self, ui: &Ui) -> usize {
        let focus = self.workspace.editor.focus();
        let Some(scene) = &self.scene else { return 1 };
        let Some(place) = scene.place_of(focus) else { return 1 };
        let line = text_fields::line_height(ui, focus, scene.view.picture, &self.workspace.editor);
        ((place.height() / line) as usize).max(1)
    }

    /// Takes what the toolkit would use before the window sees it. Returns whether the event was such a one.
    pub(super) fn take_early(&mut self, event: &Event) -> bool {
        match event {
            // It would move the keyboard focus to the buttons.
            Event::Key { key: Key::Tab, pressed, .. } => {
                self.ends_typing |= *pressed && self.workspace.is_typing();
                true
            }
            Event::PointerButton { pos, button, pressed: true, .. } => {
                self.take_from_text(event, *pos, *button)
            }
            Event::MiddleClickPaste { pos, .. } => self.take_from_text(event, *pos, PointerButton::Middle),
            // It is the middle button too, and turns easily while it is held.
            Event::MouseWheel { .. } => self.pointer.is_pulling_view(),
            _ => false,
        }
    }

    /// A text of the picture would start typing with these presses. But the middle button pulls the view, and a
    /// line above the text comes first.
    fn take_from_text(&mut self, event: &Event, position: Pos2, button: PointerButton) -> bool {
        let Some(scene) = &self.scene else { return false };
        if !matches!(scene.field_at(position), Some(Focus::Text(_))) {
            return false;
        }
        let target = scene.at(position, &self.workspace);
        let is_ours = match button {
            PointerButton::Middle => target.is_on_stage(),
            _ => matches!(target, Target::Picture(_) | Target::Stage(_)),
        };
        if is_ours {
            self.used_slider = None;
            self.pointer.handle(event, scene, &mut self.workspace);
        }
        is_ours
    }
}
