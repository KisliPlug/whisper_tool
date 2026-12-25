//! `run.sh` with stand-ins for the programs that it starts and stops.

use std::fs;
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::MutexGuard;
use std::thread;

use tempfile::TempDir;
use tool_core::mutex::lock;
use tool_fixtures::load;

use crate::TURN;
use crate::scripts::{Outcome, copy_script, search_path, texts, write_program};

/// Stands for `bin/whisper-tool`. It writes down how it was started, and answers a client as soon as it is ready.
const PROGRAM: &str = r#"#!/bin/sh
cd "$(dirname "$0")/.."
if [ "$1" = --trigger ]; then
  if [ -e serving ]; then echo "ERR unknown trigger"; fi
  exit 1
fi
printf '%s\n' "$@" > started
if [ -e broken ]; then echo "this is the reason"; exit 1; fi
touch serving
if [ -e short ]; then exit 0; fi
sleep 20
"#;

/// Stands for the former program.
const FORMER_PROGRAM: &str = "sleep 20 & wait\n";

/// Names the running Hyprland. Every login has another one.
const SESSION: &str = "HYPRLAND_INSTANCE_SIGNATURE";

/// A folder with the script and the stand-ins.
struct Repository {
    _turn: MutexGuard<'static, ()>,
    folder: TempDir,
    path: PathBuf,
}

impl Repository {
    fn new() -> Self {
        let turn = lock(&TURN);
        let folder = tempfile::tempdir().unwrap();
        // The script shows and compares the path without links.
        let path = folder.path().canonicalize().unwrap().join("repository");
        for name in ["bin", "tools"] {
            fs::create_dir_all(path.join(name)).unwrap();
        }
        copy_script("run.sh", &path);
        fs::write(path.join("main.py"), FORMER_PROGRAM).unwrap();
        let repository = Self { _turn: turn, folder, path };
        repository.write_program("bin/whisper-tool", PROGRAM);
        // The shell of a recorded case starts it.
        repository.write_program("tools/python", "#!/bin/sh\nsleep 20\n");
        repository
    }

    fn write_program(&self, name: &str, text: &str) {
        write_program(&self.path.join(name), text);
    }

    fn search_path(&self) -> String {
        search_path(&self.path.join("tools"))
    }

    fn run(&self, arguments: &[&str]) -> Outcome {
        self.run_as(&self.path, arguments, &[])
    }

    fn run_as(&self, folder: &Path, arguments: &[&str], variables: &[(String, String)]) -> Outcome {
        let output = Command::new(folder.join("run.sh"))
            .args(arguments)
            .env_remove("WHISPER_TOOL_CONFIG")
            .env("WHISPER_TOOL_SOCKET", self.path.join("socket"))
            .env("PATH", self.search_path())
            .envs(variables.iter().cloned())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        output.into()
    }

    /// Starts a program from `bin` that only waits. It is a file of its own, because the system shows the file of a
    /// process.
    fn start_program(&self, session: &str) -> u32 {
        let program = self.path.join("bin/whisper-tool");
        fs::remove_file(&program).unwrap();
        fs::copy("/bin/sleep", &program).unwrap();
        collected(Command::new(&program).arg("60").env(SESSION, session))
    }

    /// Starts a shell under another name. Its process looks like the one that `words` would start.
    fn start(&self, words: &[String], folder: &Path) -> u32 {
        let mut command = Command::new("/bin/sh");
        command.arg0(&words[0]).args(&words[1..]).current_dir(folder).env("PATH", self.search_path());
        collected(&mut command)
    }
}

/// The environment for a script that needs one variable.
fn with(name: &str, value: &str) -> [(String, String); 1] {
    [(name.to_owned(), value.to_owned())]
}

/// Starts a process that ends as soon as it is told to. A process that nobody collects would still count.
fn collected(command: &mut Command) -> u32 {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::null()).process_group(0).spawn().unwrap();
    let id = child.id();
    // The input stays open, because a shell without a script reads it. `wait` would close it.
    let input = child.stdin.take();
    thread::spawn(move || {
        child.wait().unwrap();
        drop(input);
    });
    id
}

fn is_alive(id: u32) -> bool {
    Path::new("/proc").join(id.to_string()).exists()
}

/// Ends the process with everything that it has started.
fn end(id: u32) {
    Command::new("kill").args(["-KILL", "--", &format!("-{id}")]).status().unwrap();
}

#[test]
fn the_program_is_found_and_stopped() {
    let repository = Repository::new();
    let id = repository.start_program("");
    // Also through a link, and after an update.
    let link = repository.folder.path().join("link");
    symlink(&repository.path, &link).unwrap();
    fs::remove_file(repository.path.join("bin/whisper-tool")).unwrap();
    repository.write_program("bin/whisper-tool", PROGRAM);

    let status = repository.run_as(&link, &["status"], &[]);
    assert!(status.output.contains(&format!("Running, process {id}\n")), "{}", status.output);
    assert!(status.output.contains("still loading"), "{}", status.output);
    assert!(repository.run(&["--bg"]).output.contains("Already running"));
    let stop = repository.run(&["stop"]);
    assert_eq!((stop.code, is_alive(id)), (0, false), "{}", stop.output);
    assert!(stop.output.contains("Stopped."), "{}", stop.output);
    assert!(repository.run(&["stop"]).output.contains("Not running."));
}

#[test]
fn the_former_program_is_found_as_before() {
    for case in load(env!("CARGO_MANIFEST_DIR"), "run_sh_find_daemon_pids") {
        let repository = Repository::new();
        let other = repository.folder.path().canonicalize().unwrap().join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("main.py"), FORMER_PROGRAM).unwrap();
        let place = |text: &str| {
            let text = text.replace("/repo", repository.path.to_str().unwrap());
            text.replace("/other", other.to_str().unwrap())
        };
        let mut started = Vec::new();
        for process in case.input["processes"].as_array().unwrap() {
            let words: Vec<_> = texts(&process["argv"]).iter().map(|word| place(word)).collect();
            let folder = process["cwd"].as_str().map_or_else(|| "/".to_owned(), &place);
            started.push((process["pid"].as_u64().unwrap(), repository.start(&words, Path::new(&folder))));
        }
        let status = repository.run(&["status"]);
        for (recorded, id) in started {
            let is_found = status
                .output
                .lines()
                .any(|line| line.contains("Running") && line.split(' ').any(|word| word == id.to_string()));
            let was_found = case.output["pids"].as_array().unwrap().contains(&recorded.into());
            end(id);
            assert_eq!(is_found, was_found, "case {}: {}", case.index, status.output);
        }
    }
}

#[test]
fn a_program_that_ignores_the_signals_is_ended() {
    let repository = Repository::new();
    fs::write(repository.path.join("main.py"), "trap '' INT TERM\nsleep 40 & wait\n").unwrap();
    let id = repository.start(&["python".to_owned(), "main.py".to_owned()], &repository.path);
    let restart = repository.run(&["restart", "--bg"]);
    assert!(!is_alive(id));
    // Its own child is left.
    end(id);
    assert!(restart.output.contains("Still running after 12 s"), "{}", restart.output);
    assert_eq!(restart.code, 0, "{}", restart.errors);
    end(started_program(&restart));
}

/// The process that the script has started in the background.
fn started_program(start: &Outcome) -> u32 {
    let (_, rest) = start.output.split_once("Ready, process ").unwrap();
    rest.split_once('.').unwrap().0.parse().unwrap()
}

#[test]
fn a_program_that_ends_at_once_is_not_ready() {
    let repository = Repository::new();
    fs::write(repository.path.join("broken"), "").unwrap();
    let start = repository.run(&["--bg"]);
    assert_eq!(start.code, 1);
    assert!(!start.output.contains("Ready"), "{}", start.output);
    assert!(start.errors.contains("this is the reason"), "{}", start.errors);
}

#[test]
fn nothing_starts_beside_a_copy_from_another_folder() {
    let repository = Repository::new();
    fs::write(repository.path.join("serving"), "").unwrap();
    let start = repository.run(&["--bg"]);
    assert_eq!(start.code, 0);
    assert!(start.output.contains("A copy from another folder"), "{}", start.output);
    assert!(!repository.path.join("started").exists());
}

#[test]
fn the_question_for_the_status_starts_nothing() {
    let repository = Repository::new();
    repository.write_program("tools/ydotool", "#!/bin/sh\n");
    repository.write_program("tools/ydotoold", "#!/bin/sh\ntouch \"$(dirname \"$0\")/called\"\n");
    let status = repository.run(&["status"]);
    assert_eq!(status.code, 0, "{}", status.errors);
    assert!(status.output.contains("Not running"), "{}", status.output);
    assert!(status.output.contains("No socket: "), "{}", status.output);
    assert!(!repository.path.join("tools/called").exists());
}

/// It still asks the Hyprland that is gone.
#[test]
fn a_program_from_an_earlier_login_is_reported() {
    let repository = Repository::new();
    let id = repository.start_program("before");
    let is_reported = |action, session| {
        let outcome = repository.run_as(&repository.path, &[action], &with(SESSION, session));
        outcome.output.contains("an earlier Hyprland session")
    };
    let reports =
        ["status", "start"].map(|action| ["now", "before", ""].map(|session| is_reported(action, session)));
    end(id);
    assert_eq!(reports, [[true, false, false]; 2]);
}

/// All of them are installed, but not every one works in every session.
#[test]
fn the_tools_have_to_fit_the_session() {
    let repository = Repository::new();
    fs::write(repository.path.join("short"), "").unwrap();
    for tool in ["wtype", "wl-copy", "xclip", "ydotool", "ydotoold"] {
        repository.write_program(&format!("tools/{tool}"), "#!/bin/sh\n");
    }
    let output = |action, display| {
        repository.run_as(&repository.path, &[action], &with("WAYLAND_DISPLAY", display)).output
    };
    let wayland = output("status", "wayland-1");
    assert!(wayland.contains("Clipboard: wl-copy") && wayland.contains("Paste: wtype"), "{wayland}");
    for action in ["status", "start"] {
        let x11 = output(action, "");
        assert!(x11.contains("Clipboard: xclip") && x11.contains("Paste: ydotool"), "{x11}");
    }
}

#[test]
fn a_missing_editor_is_reported() {
    let repository = Repository::new();
    fs::write(repository.path.join("short"), "").unwrap();
    assert!(repository.run(&[]).output.contains("The image editor is missing"));
    fs::remove_file(repository.path.join("serving")).unwrap();
    repository.write_program("bin/whisper-annotator", "#!/bin/sh\n");
    assert!(!repository.run(&[]).output.contains("The image editor is missing"));
}

/// What the script did, in the words of the records.
fn steps(repository: &Repository, outcome: &Outcome) -> Vec<String> {
    let mut steps = Vec::new();
    if let Some((_, argument)) = outcome.errors.split_once("Unknown argument: ") {
        steps.push(format!("error=Unknown argument: {}", argument.lines().next().unwrap()));
    }
    if outcome.errors.contains(" needs a file") {
        steps.push("error=--config requires a path".to_owned());
    }
    if outcome.output.contains("Not running.") {
        steps.push("action=stop".to_owned());
    }
    if outcome.output.contains("No socket: ") {
        steps.push("action=status".to_owned());
    }
    if outcome.output.contains("./run.sh restart") || outcome.errors.contains("./run.sh restart") {
        steps.push("action=help".to_owned());
    }
    if let Ok(arguments) = fs::read_to_string(repository.path.join("started")) {
        let config = arguments.strip_prefix("--config\n").unwrap().trim_end();
        let config = config.replace(repository.path.to_str().unwrap(), "/repo");
        let background = u8::from(outcome.output.contains("Loading."));
        steps.push(format!("action=start background={background} config={config}"));
    }
    steps
}

/// Only the exit code of mistakes is another one. It used to be 0, like that of the help.
#[test]
fn the_command_line_is_understood_as_before() {
    for case in load(env!("CARGO_MANIFEST_DIR"), "run_sh_args") {
        let repository = Repository::new();
        let arguments = texts(&case.input["argv"]);
        let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
        // In the foreground the program has to end by itself.
        if !arguments.iter().any(|argument| ["--bg", "-b"].contains(argument)) || arguments[0] == "--config" {
            fs::write(repository.path.join("short"), "").unwrap();
        }
        let variables = case.input["env"].as_object().unwrap().iter();
        let variables: Vec<_> =
            variables.map(|(name, value)| (name.clone(), value.as_str().unwrap().to_owned())).collect();
        let outcome = repository.run_as(&repository.path, &arguments, &variables);
        if outcome.output.contains("Ready, process ") {
            end(started_program(&outcome));
        }
        let expected = texts(&case.output["steps"]);
        assert_eq!(steps(&repository, &outcome), expected, "case {}", case.index);
        let has_mistake = expected[0].starts_with("error=");
        assert_eq!(outcome.code, if has_mistake { 2 } else { 0 }, "case {}", case.index);
    }
}
