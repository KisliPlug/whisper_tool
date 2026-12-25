//! The recorded behaviour of the original program, replayed with the fakes.
//!
//! Some differences are wanted: see [`changes`].

use std::fmt::Write;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tool_fixtures::{Case, load};
use whisper_tool::runtime::AfterFailedStart;

use crate::runtime::changes::{self, Change};
use crate::runtime::recorded;
use crate::runtime::world::Scene;

/// Beginnings of the lines that have no counterpart in the recordings, and of two that say more than there.
const NOT_RECORDED: [&str; 18] = [
    "audio close",
    "audio new",
    "balloon",
    "banner microphone",
    "engine stop",
    "keys bind",
    "keys stop",
    "log info BOOT",
    "log info KEY          | command hotkey ignored",
    "log info KEY          | voice hotkey ignored",
    "menu",
    "monitor stop",
    "output stop",
    "print red Whisper: ",
    "popup failed Whisper: ",
    "program_log",
    "screen stop",
    "tray",
];

/// The number and the text that follow come from the system. Every system and every language has its own.
const REASON_OF_THE_SYSTEM: &str = "sentinel check failed: [";

/// Expected and actual lines of a case.
type Comparison = [Vec<String>; 2];

/// Replays all cases of a file and names every one that is not as it should be.
fn check(name: &str, changes: &[Change], replay: fn(&Case) -> Comparison) {
    let cases = load(env!("CARGO_MANIFEST_DIR"), name);
    let mut report = String::new();
    for Change { case, reason, .. } in changes.iter().filter(|change| change.case >= cases.len()) {
        writeln!(report, "case {case} does not exist: {reason}").unwrap();
    }
    for case in &cases {
        let change = changes.iter().find(|change| change.case == case.index);
        let wanted = change.map_or(&[][..], |change| change.lines);
        let [expected, actual] = replay(case);
        let found = differences(&expected, &actual);
        if found != wanted {
            let Case { index, input, .. } = case;
            writeln!(report, "case {index}: {input}\nwanted {wanted:#?}\nfound {found:#?}").unwrap();
        }
    }
    assert!(report.is_empty(), "{name}\n{report}");
}

/// What turns the old lines into the new ones: `- ` begins a line that goes, `+ ` one that comes.
fn differences(old: &[String], new: &[String]) -> Vec<String> {
    let common = common_lines(old, new);
    let (mut left, mut right, mut differences) = (0, 0, vec![]);
    loop {
        match (old.get(left), new.get(right)) {
            (Some(line), Some(other)) if line == other => (left, right) = (left + 1, right + 1),
            (Some(line), other) if other.is_none() || common[left + 1][right] >= common[left][right + 1] => {
                differences.push(format!("- {line}"));
                left += 1;
            }
            (_, Some(line)) => {
                differences.push(format!("+ {line}"));
                right += 1;
            }
            (_, None) => return differences,
        }
    }
}

/// How many lines the ends of both lists have in common, by the places where the ends begin.
fn common_lines(old: &[String], new: &[String]) -> Vec<Vec<usize>> {
    let mut common = vec![vec![0; new.len() + 1]; old.len() + 1];
    for left in (0..old.len()).rev() {
        for right in (0..new.len()).rev() {
            common[left][right] = if old[left] == new[right] {
                common[left + 1][right + 1] + 1
            } else {
                common[left + 1][right].max(common[left][right + 1])
            };
        }
    }
    common
}

/// What the program decides itself.
fn comparable(mut lines: Vec<String>) -> Vec<String> {
    lines.retain(|line| !NOT_RECORDED.iter().any(|beginning| line.starts_with(beginning)));
    for line in &mut lines {
        if let Some(position) = line.find(REASON_OF_THE_SYSTEM) {
            line.truncate(position + REASON_OF_THE_SYSTEM.len());
        }
    }
    lines
}

fn config(case: &Case) -> Value {
    if case.input["config"].is_null() { json!({}) } else { case.input["config"].clone() }
}

/// The program is ready when the first step happens.
fn replay_steps(case: &Case) -> Comparison {
    let program = Scene { config: config(case), ..Scene::default() }.start();
    program.trace.take();
    program.forget_microphone();
    program.behaviour().change(&recorded::behaviour(case));
    if case.input["defer"] == json!(["_finalize_voice"]) {
        program.scheduler.hold("dictation");
    }
    program.run(&case.input["steps"]);
    [comparable(recorded::lines(case)), comparable(program.trace.take())]
}

#[test]
fn dictations() {
    check("app_voice", changes::DICTATIONS, replay_steps);
}

#[test]
fn commands() {
    check("app_command", changes::COMMANDS, replay_steps);
}

#[test]
fn focus_lock_files_and_microphone() {
    check("app_focus_and_tick", changes::TICKS, replay_steps);
}

/// From the start to the end. The steps in between happen as soon as the program listens.
fn replay_run(case: &Case) -> Comparison {
    let behaviour = recorded::behaviour(case);
    let steps = behaviour["while_listening"].clone();
    let after_failed_start = AfterFailedStart::Exit;
    let program = Scene { config: config(case), behaviour, after_failed_start, ..Scene::default() }.start();
    if program.exit_code().is_none() {
        program.run(&steps);
    }
    // `Ctrl+C` is no failure.
    let has_failed =
        !matches!(case.output["escapes"]["error_type"].as_str(), None | Some("KeyboardInterrupt"));
    let mut expected = comparable(recorded::lines(case));
    expected.push(format!("exit code Some({})", u8::from(has_failed)));
    let mut actual = comparable(program.trace.take());
    actual.push(format!("exit code {:?}", program.exit_code()));
    [expected, actual]
}

#[test]
fn whole_runs() {
    check("app_run", changes::RUNS, replay_run);
}

/// What was there before the start, in the words of the recording.
fn scene(setup: &Value) -> Scene {
    let with_file =
        |microphone: &str| Scene { chosen_microphone: Some(microphone.to_owned()), ..Scene::default() };
    let with_place = |before: fn(&Path)| Scene { before, ..Scene::default() };
    match setup.as_str() {
        None => Scene::default(),
        Some("whisper.input_device contains 'Realtek'") => with_file("Realtek"),
        Some("whisper.input_device contains 'default'") => with_file("default"),
        Some("whisper.shutdown already exists") => with_place(|stop_file| {
            fs::create_dir(stop_file.parent().unwrap()).unwrap();
            fs::write(stop_file, "").unwrap();
        }),
        Some("the parent of WHISPER_SHUTDOWN_FILE is a regular file") => {
            with_place(|stop_file| fs::write(stop_file.parent().unwrap(), "").unwrap())
        }
        Some(setup) => panic!("unknown setup: {setup}"),
    }
}

/// What is created from the settings. The order does not count: the original program checked the keys last.
fn replay_preparation(case: &Case) -> Comparison {
    let created = |mut lines: Vec<String>| {
        let beginnings = ["audio new", "keys bind", "log error SHUTDOWN     | failed", "stop file"];
        lines.retain(|line| beginnings.iter().any(|beginning| line.starts_with(beginning)));
        // The systems have different words for the same problem.
        let mut lines: Vec<_> =
            lines.iter().filter_map(|line| line.split(": ").next()).map(str::to_owned).collect();
        lines.sort();
        lines
    };
    let program = Scene { config: config(case), ..scene(&case.input["setup"]) }.start();
    program.run(&case.input["steps"]);
    [created(recorded::lines(case)), created(program.trace.take())]
}

#[test]
fn preparations() {
    check("app_init", &[], replay_preparation);
}
