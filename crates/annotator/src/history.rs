//! Undo and redo for the whole document.

use std::collections::VecDeque;
use std::mem;

use crate::document::Document;

const MOST_STEPS: usize = 80;

#[derive(Debug, Default)]
pub struct History {
    undo: VecDeque<Document>,
    redo: Vec<Document>,
}

impl History {
    /// Remembers the state before a change. What had been undone cannot be redone any more.
    pub fn record(&mut self, before: Document) {
        if self.undo.len() == MOST_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
    }

    /// Does nothing when there is no step left.
    pub fn undo(&mut self, document: &mut Document) {
        if let Some(earlier) = self.undo.pop_back() {
            self.redo.push(replace(document, earlier));
        }
    }

    /// Does nothing when nothing has been undone.
    pub fn redo(&mut self, document: &mut Document) {
        if let Some(later) = self.redo.pop() {
            self.undo.push_back(replace(document, later));
        }
    }

    pub fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_steps(&self) -> usize {
        self.redo.len()
    }
}

fn replace(document: &mut Document, mut other: Document) -> Document {
    other.keep_typed_text(document);
    mem::replace(document, other)
}
