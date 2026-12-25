//! What the application gets for each way of saving.

use serde_json::{Value, json};
use tool_annotator::document::Document;
use tool_annotator::export::{SaveAs, export};
use tool_core::screen::{Delivery, EditorOutcome, RgbImage};

use crate::pictures::renderer;
use crate::recorded::{cases, document, list, text};

const GREY: u8 = 200;

#[test]
fn saving_leaves_what_was_recorded() {
    let mut renderer = renderer();
    for case in cases("save_payloads") {
        let recorded = &list(&case.output)[0];
        let document = document(&json!({
            "notes": case.input["notes"], "items": case.input["items"], "activeNoteId": 1
        }));
        let outcome = export(way(&case.input["way"]), &document, &screenshot(), &mut renderer);
        match outcome {
            EditorOutcome::Discarded => panic!("case {}: nothing was saved", case.index),
            EditorOutcome::Project { image, annotations } => {
                assert_eq!(image, screenshot(), "case {}", case.index);
                let written = String::from_utf8(annotations).expect("annotations are text");
                // As text, because the order of the keys counts.
                let expected = serde_json::to_string_pretty(&recorded["metadata"]).expect("it was read");
                assert_eq!(written, expected, "case {}", case.index);
            }
            EditorOutcome::Pictures { notes, delivery } => {
                let names: Vec<_> = notes.iter().map(|note| json!(note.note_name)).collect();
                let expected = list(&recorded["images"]).iter().map(|image| image["noteName"].clone());
                assert_eq!(names, expected.collect::<Vec<_>>(), "case {}", case.index);
                assert!(notes.iter().all(|note| (note.image.width, note.image.height) == (640, 400)));
                let to_clipboard = delivery == Delivery::Files;
                assert_eq!(json!(to_clipboard), recorded["copyImageToClipboard"], "case {}", case.index);
            }
        }
    }
}

#[test]
fn every_note_gets_a_picture_with_its_own_items_only() {
    let document = document(&json!({
        "notes": [{"id": 1, "text": ""}, {"id": 2, "name": "Second", "text": ""}],
        "activeNoteId": 1,
        "items": [rectangle(1, 100), rectangle(2, 300)],
    }));
    let EditorOutcome::Pictures { notes, .. } = pictures(&document) else { panic!("no pictures") };
    let is_red = |note: usize, x: usize| {
        let start = (100 * 640 + x) * 3;
        notes[note].image.pixels[start..start + 3] == [0xff, 0x2a, 0x2a]
    };
    assert_eq!([is_red(0, 100), is_red(0, 300)], [true, false]);
    assert_eq!([is_red(1, 100), is_red(1, 300)], [false, true]);
}

#[test]
fn a_picture_without_items_stays_as_it_was() {
    let EditorOutcome::Pictures { notes, .. } = pictures(&Document::default()) else { panic!("no pictures") };
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].image, screenshot());
}

fn pictures(document: &Document) -> EditorOutcome {
    export(SaveAs::Pictures, document, &screenshot(), &mut renderer())
}

/// Its left edge is at `left`, and its middle is 100 pixels below the top of the picture.
fn rectangle(note: u32, left: u32) -> Value {
    json!({
        "id": format!("item{left}"), "noteId": note, "type": "rect", "color": "#ff2a2a", "colorName": "red",
        "width": 4, "fontSize": 20, "box": {"x": left, "y": 50, "w": 100, "h": 100},
    })
}

fn way(name: &Value) -> SaveAs {
    match text(name) {
        "save" | "ctrl_s" => SaveAs::Project,
        "png" => SaveAs::Pictures,
        "clipboard" | "ctrl_shift_s" => SaveAs::PicturesOnClipboard,
        other => panic!("no such way to save: {other}"),
    }
}

fn screenshot() -> RgbImage {
    RgbImage { width: 640, height: 400, pixels: vec![GREY; 640 * 400 * 3] }
}
