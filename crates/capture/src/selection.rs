//! What the clicks of the user mean, independent of any window.

use tool_core::screen::Rect;

use crate::geometry::{Point, region_between};

/// What has to happen on the screen after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Nothing,
    /// Shows the outline between these corners. It replaces the hint or the outline before it.
    Outline(Point, Point),
    /// Closes the picker with the region that the user has marked. `None` means cancelled.
    Finish(Option<Rect>),
}

/// Two presses of the left button mark a region, one for each corner.
#[derive(Debug, Default)]
pub struct Selection {
    stage: Stage,
}

#[derive(Clone, Copy, Debug, Default)]
enum Stage {
    #[default]
    NoCorner,
    OneCorner(Point),
    /// The region is fixed, but the button is still down. The picker stays open, because otherwise the
    /// program underneath would receive the release.
    BothCorners(Point, Point),
    Finished,
}

impl Selection {
    pub fn press(&mut self, corner: Point) -> Reaction {
        match self.stage {
            Stage::NoCorner => {
                self.stage = Stage::OneCorner(corner);
                Reaction::Outline(corner, corner)
            }
            Stage::OneCorner(first) => {
                self.stage = Stage::BothCorners(first, corner);
                Reaction::Nothing
            }
            Stage::BothCorners(..) | Stage::Finished => Reaction::Nothing,
        }
    }

    pub fn move_to(&self, position: Point) -> Reaction {
        match self.stage {
            Stage::OneCorner(first) => Reaction::Outline(first, position),
            _ => Reaction::Nothing,
        }
    }

    pub fn release(&mut self) -> Reaction {
        let Stage::BothCorners(first, second) = self.stage else {
            return Reaction::Nothing;
        };
        self.finish(region_between(first, second))
    }

    pub fn cancel(&mut self) -> Reaction {
        match self.stage {
            Stage::Finished => Reaction::Nothing,
            _ => self.finish(None),
        }
    }

    fn finish(&mut self, region: Option<Rect>) -> Reaction {
        self.stage = Stage::Finished;
        Reaction::Finish(region)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Point = Point { x: -100, y: 40 };
    const SECOND: Point = Point { x: 20, y: 10 };
    const REGION: Rect = Rect { x: -100, y: 10, width: 120, height: 30 };

    fn with_both_corners() -> Selection {
        let mut selection = Selection::default();
        assert_eq!(selection.press(FIRST), Reaction::Outline(FIRST, FIRST));
        assert_eq!(selection.release(), Reaction::Nothing);
        assert_eq!(selection.press(SECOND), Reaction::Nothing);
        selection
    }

    #[test]
    fn second_release_finishes_the_selection() {
        assert_eq!(with_both_corners().release(), Reaction::Finish(Some(REGION)));
    }

    #[test]
    fn dragging_marks_only_the_first_corner() {
        let mut selection = Selection::default();
        selection.press(FIRST);
        assert_eq!(selection.move_to(SECOND), Reaction::Outline(FIRST, SECOND));
        assert_eq!(selection.release(), Reaction::Nothing);
        assert_eq!(selection.move_to(FIRST), Reaction::Outline(FIRST, FIRST));
    }

    #[test]
    fn further_presses_change_nothing() {
        let mut selection = with_both_corners();
        assert_eq!(selection.press(FIRST), Reaction::Nothing);
        assert_eq!(selection.move_to(FIRST), Reaction::Nothing);
        assert_eq!(selection.release(), Reaction::Finish(Some(REGION)));
    }

    #[test]
    fn cancelling_works_until_the_picker_closes() {
        assert_eq!(Selection::default().cancel(), Reaction::Finish(None));
        assert_eq!(with_both_corners().cancel(), Reaction::Finish(None));
    }

    #[test]
    fn nothing_changes_the_result_afterwards() {
        let mut selection = with_both_corners();
        selection.release();
        assert_eq!(selection.cancel(), Reaction::Nothing);
        assert_eq!(selection.press(FIRST), Reaction::Nothing);
        assert_eq!(selection.move_to(FIRST), Reaction::Nothing);
        assert_eq!(selection.release(), Reaction::Nothing);
    }
}
