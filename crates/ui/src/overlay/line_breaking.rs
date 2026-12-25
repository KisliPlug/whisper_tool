//! Breaks text into lines of a given width in pixels.

/// Splits `text` at `\n` and, with a limit, wherever a line would become too wide.
///
/// A line that was too wide keeps the spaces at its end. They do not count towards its width.
pub fn wrap<'a>(text: &'a str, limit: Option<i32>, width: &dyn Fn(&str) -> i32) -> Vec<&'a str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut rest = paragraph;
        while let Some(limit) = limit.filter(|limit| !rest.is_empty() && width(rest) > *limit) {
            let (line, following) = break_line(rest, limit, width);
            lines.push(line);
            rest = following;
        }
        if !rest.is_empty() || paragraph.is_empty() {
            lines.push(rest);
        }
    }
    lines
}

/// Lines break at these characters only: a non-breaking space stays glued to its neighbours.
pub fn is_break(character: char) -> bool {
    matches!(character, ' ' | '\t'..='\r')
}

fn break_line<'a>(text: &'a str, limit: i32, width: &dyn Fn(&str) -> i32) -> (&'a str, &'a str) {
    let end = last_fitting_word(text, limit, width).unwrap_or_else(|| fitting_prefix(text, limit, width));
    let following = text[end..].trim_start_matches(is_break);
    text.split_at(text.len() - following.len())
}

/// End of the last word that fits together with the space after it.
fn last_fitting_word(text: &str, limit: i32, width: &dyn Fn(&str) -> i32) -> Option<usize> {
    text.char_indices()
        .skip(1)
        .filter(|&(index, character)| is_break(character) && !text[..index].ends_with(is_break))
        .take_while(|&(index, character)| width(&text[..index + character.len_utf8()]) <= limit)
        .last()
        .map(|(index, _)| index)
}

/// Cuts a word that is too long for a line, but never before its first character.
fn fitting_prefix(text: &str, limit: i32, width: &dyn Fn(&str) -> i32) -> usize {
    let mut ends = text.char_indices().map(|(index, character)| index + character.len_utf8());
    let first = ends.next().unwrap_or(0);
    ends.take_while(|&end| width(&text[..end]) <= limit).last().unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is one pixel wide.
    fn wrapped(text: &str, limit: i32) -> Vec<&str> {
        wrap(text, Some(limit), &|text| text.chars().count() as i32)
    }

    #[test]
    fn a_word_needs_room_for_the_space_after_it() {
        assert_eq!(wrapped("one two three", 8), ["one two ", "three"]);
        assert_eq!(wrapped("one two three", 7), ["one ", "two ", "three"]);
        assert_eq!(wrapped("one two", 7), ["one two"]);
    }

    #[test]
    fn long_words_are_cut() {
        assert_eq!(wrapped("abcdefgh ij", 3), ["abc", "def", "gh ", "ij"]);
        assert_eq!(wrapped("ёж", 0), ["ё", "ж"]);
    }

    #[test]
    fn only_ascii_spaces_break_a_line() {
        assert_eq!(wrapped("a\u{a0}b c", 4), ["a\u{a0}b ", "c"]);
        assert_eq!(wrapped("a\u{a0}b", 2), ["a\u{a0}", "b"]);
    }

    #[test]
    fn line_feeds_always_break() {
        assert_eq!(wrap("a\n\nb", None, &|_| 0), ["a", "", "b"]);
        assert_eq!(wrapped("", 5), [""]);
    }
}
