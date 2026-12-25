//! Spoken commands. The only one is "task kill" with the name of a program.

mod programs;

use std::sync::LazyLock;

use regex::Regex;

use crate::process_target::ProcessTarget;
use crate::text::collapse_spaces;

/// The wish to end a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillCommand {
    /// Every program with this in its name is meant.
    pub target: ProcessTarget,
    /// The program as it has been understood.
    pub spoken: String,
    /// The name that belongs to it, from which the target is made.
    pub resolved: String,
}

/// What the recognition makes of "task kill", in both alphabets, followed by at least one more word. It
/// often writes "Taskkill", like the program of that name.
///
/// The first word may be the end of a longer one. The text is in lower case already, but only `(?i)` takes `ſ` for `s`.
const TASK_KILL: &str = concat!(
    r"(?i)(?:(?:таск|такс|tasks?|that s|thats|test|desk|pasc|pass|ask) (?:кил|kil|heal)|task?kil|таск?кил)",
    r"[\p{L}\p{N}_]* (.+)$",
);

/// Words that people add at the end without meaning a program.
const FILLERS: &[&str] =
    &["please", "now", "all", "the", "it", "already", "пожалуйста", "всё", "все", "сейчас", "уже", "блин"];

/// `None` if the text is not a command.
pub fn parse_command(text: &str) -> Option<KillCommand> {
    static COMMAND: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(TASK_KILL).expect("the pattern is constant"));
    let text = normalize(text);
    let mut words: Vec<&str> = COMMAND.captures(&text)?.get(1)?.as_str().split(' ').collect();
    while words.last().is_some_and(|word| FILLERS.contains(word)) {
        words.pop();
    }
    let spoken = words.join(" ");
    // The recognition likes to split unknown names: "beam vision" is `beamvision`.
    let resolved = programs::process_name(&spoken).map_or_else(|| words.concat(), str::to_owned);
    Some(KillCommand { target: ProcessTarget::sanitize(&resolved)?, spoken, resolved })
}

/// Turns "Task, kill: Revit." into "task kill revit".
fn normalize(text: &str) -> String {
    const PUNCTUATION: &[char] =
        &['.', ',', '!', '?', ';', ':', '-', '—', '–', '(', ')', '"', '\'', '«', '»'];
    collapse_spaces(&text.to_lowercase().replace(PUNCTUATION, " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_in_lower_case_are_left() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "commands_normalize") {
            assert_eq!(normalize(case.input.as_str().unwrap()), case.output, "case {}", case.index);
        }
    }

    #[test]
    fn a_command_needs_a_program() {
        for text in ["", "task", "task kill", "Task, kill it now, please!", "task kill ё"] {
            assert_eq!(parse_command(text), None, "{text}");
        }
    }
}
