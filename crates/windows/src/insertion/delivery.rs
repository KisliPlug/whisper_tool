//! A text on its way into a window.

use std::sync::Mutex;

use tool_core::insertion::{InsertOutcome, NotSent, WindowId};
use tool_core::mutex::lock;

/// Shared by the thread that inserts the text and by the caller, whose patience has a limit.
///
/// Either the keys are pressed or the caller gives up, never both. Otherwise a window that wakes up late would
/// get a text that the user has pasted by hand in the meantime.
pub(super) struct Delivery {
    pub(super) text: String,
    pub(super) target: Option<WindowId>,
    stage: Mutex<Stage>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Begun,
    Copied,
    KeysPressed,
    GivenUp,
}

impl Delivery {
    pub(super) fn new(text: &str, target: Option<WindowId>) -> Self {
        Self { text: text.to_owned(), target, stage: Mutex::new(Stage::Begun) }
    }

    /// The text is on the clipboard.
    pub(super) fn note_copied(&self) {
        let mut stage = lock(&self.stage);
        if *stage == Stage::Begun {
            *stage = Stage::Copied;
        }
    }

    /// To be asked before the first key. Returns whether anybody still waits for the text.
    pub(super) fn begin_keys(&self) -> bool {
        let mut stage = lock(&self.stage);
        if *stage == Stage::GivenUp {
            return false;
        }
        *stage = Stage::KeysPressed;
        true
    }

    /// Returns how it ends, or `None` when the keys are being pressed and the end is near.
    pub(super) fn give_up(&self) -> Option<InsertOutcome> {
        let mut stage = lock(&self.stage);
        let outcome = match *stage {
            Stage::Begun => InsertOutcome::Failed("the clipboard does not answer".to_owned()),
            Stage::Copied | Stage::GivenUp => InsertOutcome::CopiedOnly(NotSent::TargetLost),
            Stage::KeysPressed => return None,
        };
        *stage = Stage::GivenUp;
        Some(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_is_pressed_after_the_caller_has_given_up() {
        let delivery = Delivery::new("text", None);
        delivery.note_copied();
        assert_eq!(delivery.give_up(), Some(InsertOutcome::CopiedOnly(NotSent::TargetLost)));
        assert!(!delivery.begin_keys());
    }

    #[test]
    fn a_text_whose_keys_are_being_pressed_is_not_given_up() {
        let delivery = Delivery::new("text", None);
        delivery.note_copied();
        assert!(delivery.begin_keys());
        assert_eq!(delivery.give_up(), None);
    }

    #[test]
    fn a_text_that_was_never_copied_has_failed() {
        let delivery = Delivery::new("text", None);
        let failure = InsertOutcome::Failed("the clipboard does not answer".to_owned());
        assert_eq!(delivery.give_up(), Some(failure));
        delivery.note_copied();
        assert!(!delivery.begin_keys());
    }
}
