//! Recorded texts are still shortened, quoted and read in the same way.

use serde_json::Value;
use tool_core::speech::LanguageRequest;
use tool_core::text::{quoted, shorten};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn recorded_texts_are_shortened_as_before() {
    for case in tool_fixtures::load(CRATE, "shorten") {
        let text = case.input["text"].as_str().unwrap();
        let limit = case.input["limit"].as_u64().unwrap() as usize;
        assert_eq!(shorten(text, limit), case.output, "case {}", case.index);
    }
}

#[test]
fn recorded_texts_are_quoted_as_before() {
    /// This picture is younger than the recording, so it was unknown then and written as a number.
    const NEW_PICTURE: usize = 47;
    for case in tool_fixtures::load(CRATE, "python_repr") {
        let text = case.input.as_str().unwrap();
        if case.index != NEW_PICTURE {
            assert_eq!(quoted(text), case.output, "case {}", case.index);
        }
    }
}

#[test]
fn recorded_languages_are_read_as_before() {
    for case in tool_fixtures::load(CRATE, "normalize_language") {
        let setting = match &case.input {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let expected = match case.output.as_str() {
            None => LanguageRequest::Configured,
            Some("auto") => LanguageRequest::Automatic,
            Some(code) => LanguageRequest::Forced(code.to_owned()),
        };
        assert_eq!(LanguageRequest::parse(&setting), expected, "case {}", case.index);
    }
}

/// Characters that were unknown at the time of the recording may be printed now.
#[test]
fn printable_characters_stay_as_they_are() {
    let recorded = tool_fixtures::document(CRATE, "python_repr_nonprintable");
    let mut next = 0;
    for range in recorded["ranges"].as_array().unwrap() {
        let [first, last] = [&range[0], &range[1]].map(|end| u32::try_from(end.as_u64().unwrap()).unwrap());
        assert_unchanged(next, first);
        next = last + 1;
    }
    assert_unchanged(next, u32::from(char::MAX) + 1);
}

fn assert_unchanged(first: u32, end: u32) {
    let special = ['\'', '\\'];
    for character in (first..end).filter_map(char::from_u32).filter(|character| !special.contains(character))
    {
        assert_eq!(
            quoted(&character.to_string()),
            format!("'{character}'"),
            "U+{:04X}",
            u32::from(character)
        );
    }
}
