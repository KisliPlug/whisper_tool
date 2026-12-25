//! Ending programs by their name, with folders that have the structure of `/proc`.

use std::path::Path;
use std::{fs, io};

use tempfile::TempDir;
use tool_core::process_target::{ProcessKiller, ProcessTarget};
use tool_fixtures::Case;
use tool_linux::NamedProcessKiller;

use crate::replay::support::{Recorder, list, load, replay, text, texts};

const OWN_ID: u32 = 4242;

/// `id` is the number of the process.
fn write_process(folder: &Path, id: &str, parent: u32, command_line: &[String]) {
    let folder = folder.join(id);
    fs::create_dir_all(&folder).expect("a folder");
    let program = command_line.first().map_or("kthreadd", String::as_str);
    let name: String = program.rsplit(['/', '\\']).next().unwrap_or_default().chars().take(15).collect();
    let entries: Vec<_> = command_line.iter().map(|entry| format!("{entry}\0")).collect();
    fs::write(folder.join("cmdline"), entries.concat()).expect("a file");
    fs::write(folder.join("stat"), format!("{id} ({name}) S {parent} 7 7 0")).expect("a file");
}

/// A printed command line does not show where a space separates two arguments.
fn split(command_line: &str) -> Vec<String> {
    // A title is one entry.
    if command_line.contains(": ") {
        return vec![command_line.to_owned()];
    }
    let mut entries: Vec<String> = Vec::new();
    for word in command_line.split_whitespace() {
        let continues_a_path = word.contains(['/', '\\']) && !word.starts_with(['/', '-']);
        match entries.last_mut() {
            Some(path) if continues_a_path => *path = format!("{path} {word}"),
            _ => entries.push(word.to_owned()),
        }
    }
    entries
}

/// The recorded table has one line per process: its number and its command line.
fn recorded_processes(table: &str) -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    for line in table.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (id, command_line) = line.split_once([' ', '\t']).unwrap_or((line, ""));
        // Threads of the kernel have a name in brackets instead of a command line.
        let command_line = if command_line.starts_with('[') { "" } else { command_line };
        write_process(folder.path(), id, u32::from(id != "1"), &split(command_line));
    }
    folder
}

/// Returns the names, and the numbers of the processes that were ended or refused it.
fn kill(processes: &TempDir, target: &str, refused: &[u32]) -> (Vec<String>, Vec<u32>) {
    let requests = Recorder::default();
    let end = |id: u32| -> io::Result<()> {
        requests.push(id);
        if refused.contains(&id) { Err(io::ErrorKind::PermissionDenied.into()) } else { Ok(()) }
    };
    let target = ProcessTarget::sanitize(target).expect("a valid name");
    let killer = NamedProcessKiller::new(processes.path().to_owned(), OWN_ID, end);
    let names = killer.kill_matching(&target).expect("a readable folder");
    (names, requests.all())
}

const CHANGED: &[(usize, &str)] = &[
    (2, "a Python program has the name of its script or module, whatever the version of Python"),
    (3, "the same"),
    (5, "the same"),
    (6, "the same"),
    (9, "threads of the kernel are no programs"),
    (17, "a tab after the number can only be in the recorded table"),
    (19, "the path of a program can contain spaces"),
    (21, "the colon of a title does not belong to the name"),
];

#[test]
fn programs_are_found_as_recorded() {
    replay("kill_processes_matching", CHANGED, |Case { index, input, output }| {
        let number = |id: &str| id.parse::<u32>().unwrap();
        let refused: Vec<_> = texts(&input["refused"]).into_iter().map(number).collect();
        let processes = recorded_processes(text(&input["ps_output"]));
        let (names, requests) = kill(&processes, text(&input["target"]), &refused);
        assert_eq!(names, texts(&output["names"]), "case {index}");
        // The first command asked for the table, the others are `kill -9 1201`.
        let recorded = list(&output["commands"])[1..].iter().map(|command| number(text(&command[2])));
        assert_eq!(requests, recorded.collect::<Vec<_>>(), "case {index}");
    });
}

#[test]
fn a_python_program_has_the_name_of_its_script() {
    let processes = recorded_processes(text(&load("kill_processes_matching")[0].input["ps_output"]));
    let ended = |target: &str| kill(&processes, target, &[]);
    let script = "revit_sync.py";
    let names = [script, script, "revit", script, "revit", "revit.exe"];
    let requests = vec![1302, 1303, 1304, 1306, 1401, 1402];
    assert_eq!(ended("revit"), (names.map(str::to_owned).to_vec(), requests));
    assert_eq!(ended("revit_sync").1, [1302, 1303, 1306]);
    // Only the interpreter that runs without a script.
    assert_eq!(ended("python"), (vec!["python3".to_owned()], vec![1305]));
    assert_eq!(ended("kthread"), (vec![], vec![]));
}

/// Number, parent and command line of every process.
fn processes(rows: &[(u32, u32, &str)]) -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    for (id, parent, command_line) in rows {
        write_process(folder.path(), &id.to_string(), *parent, &split(command_line));
    }
    folder
}

#[test]
fn everything_that_the_program_has_started_ends_with_it() {
    let processes = processes(&[
        (1, 0, "/sbin/init"),
        (100, 1, "/usr/bin/target --window"),
        (101, 100, "/usr/lib/helper"),
        (102, 101, "/usr/lib/deeper-helper"),
        (103, 1, "/usr/bin/other"),
        (104, 103, "/usr/bin/target"),
    ]);
    let names = vec!["target".to_owned(); 2];
    assert_eq!(kill(&processes, "target", &[]), (names, vec![100, 104, 101, 102]));
    // A program that goes on keeps what it has started.
    let names = vec!["target".to_owned()];
    assert_eq!(kill(&processes, "target", &[100]), (names, vec![100, 104]));
}

#[test]
fn our_own_family_is_left_alone() {
    let processes = processes(&[
        (1, 0, "/sbin/target-init"),
        (300, 1, "target-terminal"),
        (301, 300, "target-shell"),
        (OWN_ID, 301, "target-tool"),
        (4243, OWN_ID, "target-helper"),
        (4244, 4243, "target-deeper-helper"),
        (302, 300, "target-editor"),
        (303, 302, "helper"),
    ]);
    assert_eq!(kill(&processes, "target", &[]), (vec!["target-editor".to_owned()], vec![302, 303]));
}

/// The other tests write their folders themselves.
#[cfg(target_os = "linux")]
#[test]
fn the_folder_of_the_system_can_be_read() {
    let turn = tool_core::mutex::lock(&crate::TURN);
    let mut child = tool_fixtures::sleeper();
    drop(turn);
    let is_found = |own_id: u32| {
        let requests = Recorder::default();
        // Nothing may really end: others have programs with this name too.
        let refuse = |id: u32| -> io::Result<()> {
            requests.push(id);
            Err(io::ErrorKind::PermissionDenied.into())
        };
        let killer = NamedProcessKiller::new("/proc".into(), own_id, refuse);
        killer.kill_matching(&ProcessTarget::new("sleep").unwrap()).unwrap();
        requests.all().contains(&child.id())
    };
    let nobody = u32::MAX;
    let results = (is_found(nobody), is_found(std::process::id()));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(results, (true, false));
}

#[test]
fn a_folder_that_cannot_be_read_is_an_error() {
    let folder = tempfile::tempdir().unwrap().path().join("missing");
    let killer = NamedProcessKiller::new(folder, OWN_ID, |_| Ok(()));
    assert!(killer.kill_matching(&ProcessTarget::new("target").unwrap()).is_err());
}
