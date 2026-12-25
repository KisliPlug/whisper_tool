//! Reading YAML 1.1.
//!
//! The parser knows version 1.2, where `no`, `010` and `1:30` mean something else. It is used for the punctuation only;
//! what a word means is decided here.

mod word;

use std::collections::HashMap;
use std::fmt;

use saphyr_parser::{Event, Marker, Parser, ScalarStyle, StrInput, Tag};

use crate::text::shorten;

/// Keys that are not text have been dropped: no setting has such a name.
pub(super) type Mapping = HashMap<String, Node>;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Node {
    Null,
    /// `written` is what the file contains, for example `off`.
    Switch {
        on: bool,
        written: String,
    },
    /// `written` is what the file contains, for example `0x10`.
    Number {
        value: f64,
        written: String,
    },
    Text(String),
    List(Vec<Node>),
    Mapping(Mapping),
}

impl Node {
    /// Everything that says nothing counts as a mapping without keys: `null`, `off`, `0`, `""`, `[]`.
    /// `Err` contains any other value.
    pub(super) fn into_mapping(self) -> Result<Mapping, Self> {
        match self {
            Self::Mapping(mapping) => Ok(mapping),
            Self::Null | Self::Switch { on: false, .. } => Ok(Mapping::new()),
            Self::Number { value: 0.0, .. } => Ok(Mapping::new()),
            Self::Text(text) if text.is_empty() => Ok(Mapping::new()),
            Self::List(items) if items.is_empty() => Ok(Mapping::new()),
            other => Err(other),
        }
    }
}

/// The value in words for an error message.
impl fmt::Display for Node {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => formatter.write_str("null"),
            Self::Switch { written, .. } | Self::Number { written, .. } => formatter.write_str(written),
            Self::Text(text) => write!(formatter, "\"{}\"", shorten(text, 60)),
            Self::List(_) => formatter.write_str("a list"),
            Self::Mapping(_) => formatter.write_str("a group of keys"),
        }
    }
}

/// Reads the only document of a text; `Null` if there is none. The error says what is wrong and where.
pub(super) fn parse(text: &str) -> Result<Node, String> {
    // The parser would take a zero character for the end of the file.
    if let Some(character) = text.chars().find(|character| is_forbidden(*character)) {
        return Err(format!("the control character U+{:04X} is not allowed", u32::from(character)));
    }
    let mut composer = Composer::new(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut document = None;
    loop {
        match composer.advance()? {
            Event::StreamEnd => return Ok(document.unwrap_or(Node::Null)),
            Event::DocumentStart(_) if document.is_some() => {
                return Err(composer.error("only one document is allowed, a second one begins here"));
            }
            Event::DocumentStart(_) => document = Some(composer.next_node()?),
            // The beginning of the stream and the end of the document.
            _ => {}
        }
    }
}

fn is_forbidden(character: char) -> bool {
    character.is_control() && !matches!(character, '\t' | '\n' | '\r' | '\u{85}')
}

/// Builds values from the events of the parser.
struct Composer<'text> {
    events: Parser<'text, StrInput<'text>>,
    /// Where the last event begins.
    place: Marker,
    /// Values that are marked with `&name`, by the number that the parser gives to the name.
    anchors: HashMap<usize, Node>,
}

impl<'text> Composer<'text> {
    fn new(text: &'text str) -> Self {
        Self { events: Parser::new_from_str(text), place: Marker::default(), anchors: HashMap::new() }
    }

    fn advance(&mut self) -> Result<Event<'text>, String> {
        match self.events.next() {
            Some(Ok((event, span))) => {
                self.place = span.start;
                Ok(event)
            }
            Some(Err(error)) => {
                self.place = *error.marker();
                Err(self.error(error.info()))
            }
            None => Ok(Event::StreamEnd),
        }
    }

    fn error(&self, reason: impl fmt::Display) -> String {
        format!("line {}, column {}: {reason}", self.place.line(), self.place.col() + 1)
    }

    fn next_node(&mut self) -> Result<Node, String> {
        let event = self.advance()?;
        self.node(event)
    }

    /// The value that begins with this event.
    fn node(&mut self, event: Event<'text>) -> Result<Node, String> {
        let (anchor, node) = match event {
            Event::Alias(anchor) => {
                let known = self.anchors.get(&anchor).cloned();
                return known.ok_or_else(|| self.error("a value cannot contain itself"));
            }
            Event::Scalar(text, style, anchor, tag) => (anchor, self.scalar(&text, style, tag.as_deref())?),
            Event::SequenceStart(anchor, tag) => {
                self.expect_tag(tag.as_deref(), "seq")?;
                (anchor, Node::List(self.items()?))
            }
            Event::MappingStart(anchor, tag) => {
                self.expect_tag(tag.as_deref(), "map")?;
                (anchor, Node::Mapping(self.mapping()?))
            }
            _ => return Err(self.error("a value is missing here")),
        };
        // The number 0 means: no anchor.
        if anchor != 0 {
            self.anchors.insert(anchor, node.clone());
        }
        Ok(node)
    }

    fn items(&mut self) -> Result<Vec<Node>, String> {
        let mut items = Vec::new();
        loop {
            match self.advance()? {
                Event::SequenceEnd => return Ok(items),
                event => items.push(self.node(event)?),
            }
        }
    }

    /// Of equal keys the last one counts. Keys that are taken over with `<<` count less than all others.
    fn mapping(&mut self) -> Result<Mapping, String> {
        let mut own = Mapping::new();
        let mut inherited = Mapping::new();
        loop {
            match self.advance()? {
                Event::MappingEnd => break,
                Event::Scalar(key, ScalarStyle::Plain, _, None) if key == "<<" => {
                    let source = self.next_node()?;
                    inherited.extend(self.inherited_keys(source)?);
                }
                event => {
                    let key = self.key(event)?;
                    let value = self.next_node()?;
                    if let Some(key) = key {
                        own.insert(key, value);
                    }
                }
            }
        }
        inherited.extend(own);
        Ok(inherited)
    }

    fn key(&mut self, event: Event<'text>) -> Result<Option<String>, String> {
        match self.node(event)? {
            Node::Text(name) => Ok(Some(name)),
            Node::List(_) | Node::Mapping(_) => Err(self.error("a key must be a single word")),
            _ => Ok(None),
        }
    }

    /// `<<: *base` or `<<: [*first, *second]`. Of several sources the first one counts most.
    fn inherited_keys(&self, source: Node) -> Result<Mapping, String> {
        let sources = match source {
            Node::List(sources) => sources,
            source => vec![source],
        };
        let mut keys = Mapping::new();
        for source in sources.into_iter().rev() {
            let Node::Mapping(mapping) = source else {
                return Err(self.error("`<<` can only take over the keys of a group"));
            };
            keys.extend(mapping);
        }
        Ok(keys)
    }

    fn scalar(&self, text: &str, style: ScalarStyle, tag: Option<&Tag>) -> Result<Node, String> {
        let Some(tag) = tag else {
            let is_word = style == ScalarStyle::Plain;
            return Ok(if is_word { word::meaning(text) } else { Node::Text(text.to_owned()) });
        };
        if is_core_tag(tag, "str") || full_name(tag) == "!" {
            return Ok(Node::Text(text.to_owned()));
        }
        let node = word::meaning(text);
        let fits = match &node {
            Node::Null => is_core_tag(tag, "null"),
            Node::Switch { .. } => is_core_tag(tag, "bool"),
            Node::Number { value, .. } => {
                is_core_tag(tag, "float") || is_core_tag(tag, "int") && value.fract() == 0.0
            }
            _ => false,
        };
        if fits { Ok(node) } else { Err(self.unusable(tag)) }
    }

    fn expect_tag(&self, tag: Option<&Tag>, name: &str) -> Result<(), String> {
        match tag {
            Some(tag) if !is_core_tag(tag, name) => Err(self.unusable(tag)),
            _ => Ok(()),
        }
    }

    fn unusable(&self, tag: &Tag) -> String {
        self.error(format_args!("the tag {} cannot be used here", full_name(tag)))
    }
}

/// Whether the tag means the same as `!!name`.
fn is_core_tag(tag: &Tag, name: &str) -> bool {
    full_name(tag).strip_prefix("tag:yaml.org,2002:") == Some(name)
}

/// The parser splits a tag in different places, depending on how it is written.
fn full_name(tag: &Tag) -> String {
    format!("{}{}", tag.handle, tag.suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Node {
        Node::Text(text.to_owned())
    }

    /// The document as a mapping. `None`: it has no such key.
    fn value(document: &str, key: &str) -> Option<Node> {
        parse(document).unwrap().into_mapping().unwrap().remove(key)
    }

    #[test]
    fn quotes_and_tags_turn_a_word_into_text() {
        assert!(matches!(value("a: no", "a"), Some(Node::Switch { on: false, .. })));
        for document in ["a: 'no'", "a: \"no\"", "a: !!str no", "a: ! no", "a: >-\n  no", "'a': \"no\""] {
            assert_eq!(value(document, "a"), Some(text("no")), "{document}");
        }
    }

    #[test]
    fn a_tag_must_fit_the_word() {
        let fitting = ["!!int '7'", "!!float 7", "!!bool 'yes'", "!!null ~", "!!seq [7]", "!!map {a: 7}"];
        for document in fitting {
            assert!(parse(document).is_ok(), "{document}");
        }
        for document in ["!!int 7.5", "!!float yes", "!!bool 1", "!!seq {}", "!!set {a}", "!secret 7"] {
            assert!(parse(document).unwrap_err().contains("the tag"), "{document}");
        }
    }

    #[test]
    fn the_last_of_equal_keys_counts_and_other_keys_than_text_are_dropped() {
        let document = "a: first\na: last\n1: one\nyes: two\n~: three\n";
        let mapping = parse(document).unwrap().into_mapping().unwrap();
        assert_eq!(mapping, Mapping::from([("a".to_owned(), text("last"))]));
    }

    #[test]
    fn keys_of_another_group_can_be_taken_over() {
        let groups = "one: &one {a: 1a, b: 1b}\ntwo: &two {b: 2b, c: 2c, d: 2d}\n";
        let document = format!("{groups}both:\n  d: own\n  <<: [*one, *two]\n");
        let both = value(&document, "both").unwrap().into_mapping().unwrap();
        let expected = [("a", "1a"), ("b", "1b"), ("c", "2c"), ("d", "own")];
        assert_eq!(both, Mapping::from(expected.map(|(key, value)| (key.to_owned(), text(value)))));
        assert!(parse("<<: 5").unwrap_err().contains("`<<`"));
    }

    #[test]
    fn an_error_names_the_place() {
        let errors = [
            ("a: b\nc: !secret d\n", "line 2, column 4: the tag !secret cannot be used here"),
            ("a: b\n---\nc: d\n", "line 2, column 1: only one document is allowed, a second one begins here"),
            ("a: b\0c", "the control character U+0000 is not allowed"),
        ];
        for (document, error) in errors {
            assert_eq!(parse(document), Err(error.to_owned()));
        }
        assert!(parse("a: b: c").unwrap_err().starts_with("line 1, column "));
    }

    #[test]
    fn nothing_counts_as_a_mapping_without_keys() {
        for document in ["", "# comment", "---\n...", "null", "off", "0", "0.0", "''", "[]", "{}", "\u{feff}"]
        {
            assert_eq!(parse(document).unwrap().into_mapping(), Ok(Mapping::new()), "{document:?}");
        }
        for (document, words) in
            [("on", "on"), ("0x10", "0x10"), ("two\n words", "\"two words\""), ("[a]", "a list")]
        {
            assert_eq!(parse(document).unwrap().into_mapping().unwrap_err().to_string(), words);
        }
    }
}
