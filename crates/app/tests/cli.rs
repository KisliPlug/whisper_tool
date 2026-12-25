//! Recorded command lines.

use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::Value;
use whisper_tool::cli::{self, Invocation};

/// Command lines with another answer than before.
const CHANGED: &[(usize, &str)] = &[
    (3, "an empty path is refused at once and not when the file is opened"),
    (4, "the same with `--config=`"),
    (20, "`--list` was ambiguous between two names of the same option"),
    (21, "the same with `--l`"),
    (45, "a lone `--` ends the options, and nothing follows it"),
];

#[test]
fn recorded_command_lines_lead_to_the_same_mode() {
    for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "cli_routes") {
        let arguments = words(&case.input);
        let invocation = with_default_config(cli::parse(&arguments));
        let change = CHANGED.iter().find(|(index, _)| *index == case.index);
        assert_eq!(
            invocation == recorded(&case.output, &invocation),
            change.is_none(),
            "case {}: {arguments:?} leads to {invocation:?}, {change:?}",
            case.index
        );
    }
}

/// The mode that the recorded calls belong to. The wording of a message is not compared.
fn recorded(output: &Value, invocation: &Invocation) -> Invocation {
    let calls = output["calls"].as_array().expect("a list of calls");
    let Some(first) = calls.first() else {
        let text =
            if let Invocation::Message { text, .. } = invocation { text.clone() } else { String::new() };
        let exit_code =
            output["exit_code"].as_u64().and_then(|code| code.try_into().ok()).expect("an exit code");
        return Invocation::Message { text, exit_code };
    };
    if first.get("trigger_cli").is_some() {
        return Invocation::Trigger(words(&first["trigger_cli"]));
    }
    let config = first["Config.load"].as_str().map(PathBuf::from);
    if calls[1].get("print_input_devices").is_some() {
        Invocation::ListInputDevices { config }
    } else {
        Invocation::Run { config, after_restart: false }
    }
}

/// The recorded version did not tell a missing option from the usual name of the file.
fn with_default_config(invocation: Invocation) -> Invocation {
    let named = |config: Option<PathBuf>| config.or_else(|| Some("config.yaml".into()));
    match invocation {
        Invocation::Run { config, after_restart } => Invocation::Run { config: named(config), after_restart },
        Invocation::ListInputDevices { config } => Invocation::ListInputDevices { config: named(config) },
        other => other,
    }
}

fn words(list: &Value) -> Vec<OsString> {
    list.as_array().expect("a list").iter().map(|word| word.as_str().expect("a word").into()).collect()
}
