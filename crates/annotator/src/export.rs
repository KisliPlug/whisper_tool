//! What the application gets when the user saves.

use tool_core::screen::{Delivery, EditorOutcome, NotePicture, RgbImage};

use crate::document::{Document, Note};
use crate::metadata::{Annotations, Size};
use crate::render::Renderer;

/// The buttons for saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAs {
    /// The clean picture, with notes and drawings as data next to it.
    Project,
    /// One finished picture per note.
    Pictures,
    /// The same, and the files go to the clipboard.
    PicturesOnClipboard,
}

pub fn export(
    save_as: SaveAs,
    document: &Document,
    picture: &RgbImage,
    renderer: &mut Renderer,
) -> EditorOutcome {
    let pictures = |renderer: &mut Renderer, delivery| EditorOutcome::Pictures {
        notes: exported_notes(document)
            .map(|note| finished_picture(note, document, picture, renderer))
            .collect(),
        delivery,
    };
    match save_as {
        SaveAs::Project => {
            EditorOutcome::Project { image: picture.clone(), annotations: annotations(document, picture) }
        }
        SaveAs::Pictures => pictures(renderer, Delivery::PathOfFirst),
        SaveAs::PicturesOnClipboard => pictures(renderer, Delivery::Files),
    }
}

/// Without any content the first note stands for the clean picture.
fn exported_notes(document: &Document) -> impl Iterator<Item = &Note> {
    let empty = document.notes_with_content().next().is_none();
    let first = document.notes().first().filter(|_| empty);
    document.notes_with_content().chain(first)
}

fn finished_picture(
    note: &Note,
    document: &Document,
    picture: &RgbImage,
    renderer: &mut Renderer,
) -> NotePicture {
    NotePicture {
        image: renderer.draw_on_picture(picture, document.items_of(note.id)),
        note_name: Some(note.display_name()),
    }
}

fn annotations(document: &Document, picture: &RgbImage) -> Vec<u8> {
    let size = Size { width: picture.width, height: picture.height };
    serde_json::to_vec_pretty(&Annotations::new(document, size)).expect("texts and numbers can be written")
}
