//! Notes, items and what is saved of them.

use serde_json::{Value, json};
use tool_annotator::color::StrokeColor;
use tool_annotator::history::History;
use tool_annotator::item::{ItemId, NoteId};
use tool_annotator::metadata::{Annotations, Size};
use tool_annotator::tool::Tool;
use tool_annotator::wheel::RingButton;

use crate::recorded::{cases, document, draft, item, whole};

#[test]
fn colors_and_tools_keep_their_names_and_places() {
    let expected = &cases("constants")[0].output;
    let colors: Vec<_> = StrokeColor::ALL.iter().map(|color| json!([color.name(), color.hex()])).collect();
    assert_eq!(Value::from(colors), expected["colors"]);

    let ring = expected["ring_tools"].as_array().expect("a list of tools");
    assert_eq!(RingButton::all().count(), ring.len());
    for (button, name) in RingButton::all().zip(ring) {
        let RingButton::Tool(tool) = button else {
            assert_eq!(name, "clear");
            continue;
        };
        let name = name.as_str().expect("a name");
        assert_eq!(tool.label(), expected["tool_labels"][name], "{name}");
        assert_eq!(tool.letter().to_string(), expected["tool_shortcuts"][name], "{name}");
        assert_eq!(Tool::by_letter(tool.letter()), Some(tool), "{name}");
    }
}

#[test]
fn a_drawing_must_be_large_enough() {
    for case in cases("finalize_draft") {
        let finished = draft(&case.input["draft"]).finish(ItemId(0), NoteId(whole(&case.input["noteId"])));
        let expected = (!case.output.is_null()).then(|| item(&case.output));
        assert_eq!(finished, expected, "case {}", case.index);
    }
}

#[test]
fn typed_text_survives_undo_and_redo() {
    for case in cases("preserve_live_text") {
        let (earlier, current) = (document(&case.input[0]), document(&case.input[1]));
        let expected = document(&case.output);

        let mut undone = current.clone();
        let mut history = History::default();
        history.record(earlier.clone());
        history.undo(&mut undone);
        assert_eq!(undone, expected, "case {}, undo", case.index);
        history.redo(&mut undone);
        assert_eq!(undone, current, "case {}, redo", case.index);
    }
}

#[test]
fn annotations_describe_the_drawing_in_whole_pixels() {
    for case in cases("build_metadata") {
        let size = &case.input[1];
        let size = Size { width: whole(&size["width"]), height: whole(&size["height"]) };
        let annotations = Annotations::new(&document(&case.input[0]), size);
        let written = serde_json::to_string_pretty(&annotations).expect("annotations can be written");
        // As text, because the order of the keys counts.
        let expected = serde_json::to_string_pretty(&case.output).expect("the case can be written");
        assert_eq!(written, expected, "case {}", case.index);
    }
}
