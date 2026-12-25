//! Recorded phrases still lead to the same commands.

use serde_json::{Value, json};
use tool_core::commands::{KillCommand, parse_command};

/// Phrases that ended nothing before: "task kill" written as one word, and programs whose process has
/// another name than the one people say.
const UNDERSTOOD_NOW: &[(&str, &str)] = &[
    ("taskkill revit", "revit"),
    ("Taskkill Revit.", "revit"),
    ("таскил ревит", "revit"),
    ("таскилл ревит", "revit"),
    ("taskkill /f /im revit.exe", "fimrevitexe"),
    ("task kill VS Code", "code"),
    ("task kill Visual Studio Code", "code"),
    ("task kill auto cad", "acad"),
    ("task kill Power Point", "powerpnt"),
];

#[test]
fn recorded_phrases_are_understood_as_before() {
    for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "commands_parse") {
        let phrase = case.input.as_str().unwrap();
        let command = parse_command(phrase);
        if let Some((_, target)) = UNDERSTOOD_NOW.iter().find(|(changed, _)| *changed == phrase) {
            assert_eq!(command.unwrap().target.as_str(), *target, "{phrase}");
            continue;
        }
        let command = command.map_or(Value::Null, |command| recorded_form(&command));
        assert_eq!(command, case.output, "case {}: {phrase}", case.index);
    }
}

/// These are texts that the recognition has made of spoken commands.
#[test]
fn a_command_may_be_written_as_one_word() {
    let phrases = [
        ("Taskkill Notepad", "notepad"),
        ("Taskkill Calculator", "calculator"),
        ("Taskkill, Autocad.", "acad"),
    ];
    for (phrase, target) in phrases {
        assert_eq!(parse_command(phrase).unwrap().target.as_str(), target, "{phrase}");
    }
    for phrase in ["Taskkill", "Taskkill now, please."] {
        assert_eq!(parse_command(phrase), None, "{phrase}");
    }
}

fn recorded_form(command: &KillCommand) -> Value {
    json!({
        "action": "kill_process",
        "target": command.target.as_str(),
        "spoken": command.spoken,
        "resolved": command.resolved,
    })
}
