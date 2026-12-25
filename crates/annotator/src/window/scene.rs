//! Where things were in the last frame: what the user saw while pressing a button or moving the pointer.

use eframe::egui::{Pos2, Rect};

use super::convert::point;
use super::layout::{WheelPart, WindowLayout};
use super::view::StageView;
use crate::editor::Focus;
use crate::geometry::Point;
use crate::workspace::Workspace;

#[derive(Clone, Debug)]
pub(super) struct Scene {
    pub(super) layout: WindowLayout,
    pub(super) view: StageView,
    /// The text fields, the one at the bottom first.
    pub(super) fields: Vec<(Focus, Rect)>,
}

/// What lies on top at a place of the window. The points are places of the picture, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Wheel(WheelPart),
    Field(Focus),
    /// A free place of the picture, or one where a line covers a text.
    Picture(Point),
    /// Next to the picture.
    Stage(Point),
    /// Buttons and bars. The window toolkit handles them.
    Other,
}

impl Target {
    /// Whether it is scrolled and zoomed together with the picture.
    pub(super) fn is_on_stage(self) -> bool {
        matches!(self, Self::Picture(_) | Self::Stage(_) | Self::Field(Focus::Text(_)))
    }
}

impl Scene {
    pub(super) fn at(&self, position: Pos2, workspace: &Workspace) -> Target {
        let wheel = self.layout.wheel(&workspace.wheel);
        if let Some(part) = wheel.part_at(point(position), workspace.wheel.section()) {
            return Target::Wheel(part);
        }
        let place = self.view.picture.to_picture(position);
        match self.field_at(position) {
            Some(Focus::Text(text)) if workspace.editor.is_text_covered(text, place) => {}
            Some(field) => return Target::Field(field),
            None => {}
        }
        if !self.view.visible.contains(position) {
            Target::Other
        } else if self.view.picture.place.contains(position) {
            Target::Picture(place)
        } else {
            Target::Stage(place)
        }
    }

    /// The topmost one, although something else may cover it. The toolkit gives all presses there to it.
    pub(super) fn field_at(&self, position: Pos2) -> Option<Focus> {
        let field = self.fields.iter().rev().find(|(_, place)| place.contains(position));
        field.map(|(focus, _)| *focus)
    }

    /// The part of this text field that can be seen.
    pub(super) fn place_of(&self, field: Focus) -> Option<Rect> {
        self.fields.iter().find(|(focus, _)| *focus == field).map(|(_, place)| *place)
    }
}
