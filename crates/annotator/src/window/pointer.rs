//! Follows the mouse buttons: what a press takes hold of, and what happens until the release.

use eframe::egui::{Event, PointerButton, Pos2, Vec2};

use super::convert::point;
use super::layout::WheelPart;
use super::scene::{Scene, Target};
use crate::color::StrokeColor;
use crate::editor::Picking;
use crate::wheel::{RingButton, Section};
use crate::workspace::{Command, Workspace};

/// How far the dot has to be pulled before the wheel follows. Less is a click.
const DRAG_START: f32 = 4.0;

/// What a pressed button holds.
#[derive(Clone, Copy, Debug)]
enum Grip {
    /// The editor draws, moves or selects.
    Picture,
    /// The view of the picture is pulled through the window.
    View {
        pressed_at: Pos2,
        scroll: Vec2,
    },
    Dot {
        pressed_at: Pos2,
        pulled: bool,
    },
    /// The wheel next to its dot.
    Wheel,
}

#[derive(Debug, Default)]
pub(super) struct Pointer {
    /// Only one button counts at a time.
    held: Option<(PointerButton, Grip)>,
    scroll: Option<Vec2>,
}

impl Pointer {
    pub(super) fn handle(&mut self, event: &Event, scene: &Scene, workspace: &mut Workspace) {
        match *event {
            Event::PointerButton { pos, button, pressed: true, modifiers } if self.held.is_none() => {
                let target = scene.at(pos, workspace);
                leave_other_field(target, workspace);
                let grip = match button {
                    PointerButton::Primary => {
                        let picking = if modifiers.shift { Picking::Toggle } else { Picking::Replace };
                        press(target, picking, pos, workspace)
                    }
                    PointerButton::Middle if target.is_on_stage() => {
                        Some(Grip::View { pressed_at: pos, scroll: scene.view.scroll })
                    }
                    _ => press_wheel(target, workspace),
                };
                self.held = grip.map(|grip| (button, grip));
            }
            Event::PointerButton { pos, button, pressed: false, .. } => {
                if let Some((_, grip)) = self.held.take_if(|(held, _)| *held == button) {
                    release(grip, scene.at(pos, workspace), workspace);
                }
            }
            Event::PointerMoved(position) => self.move_to(position, scene, workspace),
            // The release will go to another window.
            Event::WindowFocused(false) => {
                if let Some((_, Grip::Picture)) = self.held.take() {
                    workspace.editor.release();
                }
            }
            _ => {}
        }
    }

    /// Whether the view is being pulled through the window.
    pub(super) fn is_pulling_view(&self) -> bool {
        matches!(self.held, Some((_, Grip::View { .. })))
    }

    /// Where the view has to go, if it was pulled since the last call.
    pub(super) fn take_scroll(&mut self) -> Option<Vec2> {
        self.scroll.take()
    }

    fn move_to(&mut self, position: Pos2, scene: &Scene, workspace: &mut Workspace) {
        match &mut self.held {
            Some((_, Grip::Picture)) => workspace.editor.drag_to(scene.view.picture.to_picture(position)),
            Some((_, Grip::View { pressed_at, scroll })) => {
                self.scroll = Some(*scroll - (position - *pressed_at));
            }
            Some((_, Grip::Dot { pressed_at, pulled })) => {
                *pulled |= pressed_at.distance(position) >= DRAG_START;
                if *pulled {
                    workspace.wheel.drag_to(point(position), scene.layout.stage);
                }
            }
            Some((_, Grip::Wheel)) | None => highlight(scene.at(position, workspace), workspace),
        }
    }
}

/// Typing ends with a press anywhere outside of the field.
fn leave_other_field(target: Target, workspace: &mut Workspace) {
    if target != Target::Field(workspace.editor.focus()) {
        workspace.editor.leave_field();
    }
}

/// With the main button.
fn press(target: Target, picking: Picking, position: Pos2, workspace: &mut Workspace) -> Option<Grip> {
    match target {
        Target::Picture(place) => {
            workspace.editor.press(place, picking);
            Some(Grip::Picture)
        }
        // Items may reach beyond the edge of the picture.
        Target::Stage(place) if workspace.editor.can_pick(place) => {
            workspace.editor.press(place, picking);
            Some(Grip::Picture)
        }
        Target::Wheel(WheelPart::Dot) => Some(Grip::Dot { pressed_at: position, pulled: false }),
        _ => press_wheel(target, workspace),
    }
}

/// Every button of the mouse works here.
fn press_wheel(target: Target, workspace: &mut Workspace) -> Option<Grip> {
    match target {
        Target::Wheel(WheelPart::Section(section)) => {
            workspace.wheel.choose_section(section);
            Some(Grip::Wheel)
        }
        Target::Wheel(WheelPart::Button(_) | WheelPart::Gap) => Some(Grip::Wheel),
        _ => None,
    }
}

fn release(grip: Grip, target: Target, workspace: &mut Workspace) {
    match (grip, target) {
        (Grip::Picture, _) => workspace.editor.release(),
        (Grip::Dot { pulled: false, .. }, _) => workspace.run(Command::ToggleWheel),
        (Grip::Wheel, Target::Wheel(WheelPart::Button(index))) => press_button(index, workspace),
        _ => {}
    }
}

fn press_button(index: usize, workspace: &mut Workspace) {
    if workspace.wheel.section() == Some(Section::Colors) {
        workspace.editor.choose_color(StrokeColor::ALL[index]);
    } else if let Some(button) = RingButton::all().nth(index) {
        workspace.press_ring(button);
    }
}

fn highlight(target: Target, workspace: &mut Workspace) {
    let Target::Wheel(WheelPart::Button(index)) = target else { return };
    if workspace.wheel.section() == Some(Section::Colors) {
        return;
    }
    if let Some(button) = RingButton::all().nth(index) {
        workspace.wheel.highlight(button);
    }
}
