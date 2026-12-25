//! Text rules of log lines and popups.

use std::sync::LazyLock;

use regex::Regex;

/// White space as the log format defines it: Unicode white space plus U+001C to U+001F.
pub fn is_space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

/// The words of a text, without empty ones.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}

/// Turns every run of white space into one space and trims both ends.
pub fn collapse_spaces(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

/// Collapses white space and cuts the text to `limit` characters, the last three being dots.
pub fn shorten(text: &str, limit: usize) -> String {
    const ELLIPSIS: &str = "...";
    let text = collapse_spaces(text);
    if text.chars().count() <= limit {
        return text;
    }
    let head: String = text.chars().take(limit.saturating_sub(ELLIPSIS.len())).collect();
    format!("{}{ELLIPSIS}", head.trim_end_matches(is_space))
}

/// Quotes a text for a log line so that one line stays one line. The format is that of `repr` in Python.
pub fn quoted(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push(quote);
    for character in text.chars() {
        push_escaped(&mut quoted, character, quote);
    }
    quoted.push(quote);
    quoted
}

fn push_escaped(target: &mut String, character: char, quote: char) {
    match character {
        '\\' => target.push_str(r"\\"),
        '\n' => target.push_str(r"\n"),
        '\r' => target.push_str(r"\r"),
        '\t' => target.push_str(r"\t"),
        _ if character == quote => target.extend(['\\', character]),
        _ if is_unprintable(character) => target.push_str(&code_point_escape(character.into())),
        _ => target.push(character),
    }
}

/// Control characters, unassigned code points and every white space except the ordinary one.
fn is_unprintable(character: char) -> bool {
    static UNPRINTABLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[\p{C}\p{Z}]$").expect("the pattern is constant"));
    if character.is_ascii() {
        return character.is_ascii_control();
    }
    UNPRINTABLE.is_match(character.encode_utf8(&mut [0; 4]))
}

fn code_point_escape(code_point: u32) -> String {
    match code_point {
        0..=0xff => format!(r"\x{code_point:02x}"),
        0x100..=0xffff => format!(r"\u{code_point:04x}"),
        _ => format!(r"\U{code_point:08x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorten_counts_characters_and_trims_before_the_dots() {
        assert_eq!(shorten("  один \n два  ", 20), "один два");
        assert_eq!(shorten("абвгд", 5), "абвгд");
        assert_eq!(shorten("абвгде", 5), "аб...");
        assert_eq!(shorten("а бвгде", 5), "а...");
    }

    #[test]
    fn quoted_prefers_single_quotes() {
        assert_eq!(quoted("plain"), "'plain'");
        assert_eq!(quoted("it's"), "\"it's\"");
        assert_eq!(quoted("it's \"so\""), r#"'it\'s "so"'"#);
    }

    #[test]
    fn quoted_keeps_letters_and_escapes_control_characters() {
        assert_eq!(quoted("привет 👋"), "'привет 👋'");
        assert_eq!(quoted("a\\b\n\t\r"), r"'a\\b\n\t\r'");
        assert_eq!(quoted("\u{1}\u{a0}\u{200b}\u{e000}"), r"'\x01\xa0\u200b\ue000'");
        assert_eq!(quoted("\u{10ffff}"), r"'\U0010ffff'");
    }
}
