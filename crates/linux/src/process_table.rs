//! The programs that are running and who has started them, read from `/proc`.

use std::path::Path;
use std::{fs, io, iter};

pub(crate) struct Process {
    pub(crate) id: u32,
    parent: u32,
    /// The beginning of the name of its file. Most programs leave it as it is.
    short_name: String,
    /// The program and its arguments. Empty for threads of the kernel, and for programs that have ended
    /// but are still listed.
    command_line: Vec<String>,
}

impl Process {
    fn read(id: u32, folder: &Path) -> io::Result<Self> {
        let command_line = fs::read(folder.join("cmdline"))?;
        let command_line = String::from_utf8_lossy(&command_line);
        let command_line = command_line.split_terminator('\0').map(str::to_owned).collect();
        let stat = fs::read(folder.join("stat"))?;
        let stat = String::from_utf8_lossy(&stat);
        let (short_name, parent) = short_name_and_parent(&stat).ok_or(io::ErrorKind::InvalidData)?;
        Ok(Self { id, parent, short_name: short_name.to_owned(), command_line })
    }

    /// What the user calls the program, in lower case. For a Python program this is the name of the
    /// script or of the module.
    pub(crate) fn name(&self) -> Option<String> {
        let (program, arguments) = self.command_line.split_first()?;
        // Services write a title in this place, for example `sshd: user@pts/0`.
        let program = program.split(": ").next().unwrap_or_default();
        let has_arguments = arguments.iter().any(|argument| !argument.is_empty());
        let program = if has_arguments || self.is_named(base_name(program)) {
            base_name(program)
        } else {
            // Some programs put their arguments there as well, for example every process of Chromium.
            base_name(program.split(' ').next().unwrap_or_default())
        };
        let name = if is_python(program) { python_script(arguments).unwrap_or(program) } else { program };
        Some(name.to_lowercase())
    }

    fn is_named(&self, name: &str) -> bool {
        // The system does not keep more bytes.
        const LENGTH: usize = 15;
        name.as_bytes().iter().take(LENGTH).eq(self.short_name.as_bytes())
    }
}

/// `4242 (name) S 4200 ...`: the name can contain anything, also a parenthesis.
fn short_name_and_parent(stat: &str) -> Option<(&str, u32)> {
    let (start, fields) = stat.rsplit_once(')')?;
    let (_, short_name) = start.split_once('(')?;
    Some((short_name, fields.split_whitespace().nth(1)?.parse().ok()?))
}

fn base_name(path: &str) -> &str {
    // Programs that run in Wine have a path with backslashes.
    const SEPARATORS: [char; 2] = ['/', '\\'];
    path.trim_end_matches(SEPARATORS).rsplit(SEPARATORS).next().unwrap_or_default()
}

/// `python`, `python3.12`, `micropython`
fn is_python(program: &str) -> bool {
    program.trim_end_matches(|part: char| part.is_ascii_digit() || part == '.').ends_with("python")
}

/// `None` when the interpreter runs without a script.
fn python_script(arguments: &[String]) -> Option<&str> {
    let mut arguments = arguments.iter().map(String::as_str);
    loop {
        match arguments.next()? {
            "-m" => return arguments.next(),
            // The code itself follows, or it comes from the standard input.
            "-c" | "-" => return None,
            // These options have a value.
            "-W" | "-X" => {
                arguments.next();
            }
            option if option.starts_with('-') => {}
            path => return Some(base_name(path)),
        }
    }
}

pub(crate) struct ProcessTable(Vec<Process>);

impl ProcessTable {
    /// `folder` is `/proc`. It has a folder for every process, named after its number.
    pub(crate) fn read(folder: &Path) -> io::Result<Self> {
        let mut processes = Vec::new();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let Some(id) = entry.file_name().to_str().and_then(|name| name.parse().ok()) else { continue };
            // An error means that the process has ended since the folder was listed.
            if let Ok(process) = Process::read(id, &entry.path()) {
                processes.push(process);
            }
        }
        processes.sort_unstable_by_key(|process| process.id);
        Ok(Self(processes))
    }

    pub(crate) fn processes(&self) -> &[Process] {
        &self.0
    }

    /// The process with everything that it was started from and everything that it has started.
    pub(crate) fn family(&self, id: u32) -> Vec<u32> {
        let ancestors = iter::successors(self.parent(id), |id| self.parent(*id));
        let mut family = self.with_descendants(vec![id]);
        // A number that was used again while the table was read could make the line of parents a circle.
        family.extend(ancestors.take(self.0.len()));
        family
    }

    /// Adds everything that these processes have started, directly or not.
    pub(crate) fn with_descendants(&self, mut ids: Vec<u32>) -> Vec<u32> {
        let mut position = 0;
        while let Some(&parent) = ids.get(position) {
            for child in self.0.iter().filter(|process| process.parent == parent) {
                if !ids.contains(&child.id) {
                    ids.push(child.id);
                }
            }
            position += 1;
        }
        ids
    }

    fn parent(&self, id: u32) -> Option<u32> {
        self.0.iter().find(|process| process.id == id).map(|process| process.parent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(command_line: &[&str]) -> Option<String> {
        name_of("", command_line)
    }

    fn name_of(short_name: &str, command_line: &[&str]) -> Option<String> {
        let command_line = command_line.iter().map(ToString::to_string).collect();
        Process { id: 1, parent: 0, short_name: short_name.to_owned(), command_line }.name()
    }

    #[test]
    fn the_name_is_the_last_part_of_the_path() {
        assert_eq!(name(&["/opt/Autodesk Revit/Revit", "--foo"]).as_deref(), Some("revit"));
        let in_wine = r"C:\Program Files\Target\target.exe";
        assert_eq!(name_of("target.exe", &[in_wine]).as_deref(), Some("target.exe"));
        assert_eq!(name(&["sshd: user@pts/0", "", ""]).as_deref(), Some("sshd"));
        assert_eq!(name(&[]), None);
    }

    #[test]
    fn arguments_in_the_place_of_the_program_do_not_belong_to_its_name() {
        let address = "/opt/google/chrome/chrome https://example.com/page";
        assert_eq!(name_of("chrome", &[address, ""]).as_deref(), Some("chrome"));
        let renderer = "/opt/google/chrome/chrome --type=renderer --user-data-dir=/home/user/.config/browser";
        assert_eq!(name_of("chrome", &[renderer]).as_deref(), Some("chrome"));
        // These spaces belong to the file itself.
        let program = "/opt/Autodesk Revit/Revit Content Service";
        assert_eq!(name_of("Revit Content S", &[program]).as_deref(), Some("revit content service"));
    }

    #[test]
    fn a_python_program_has_the_name_of_its_script() {
        let cases: [(&[&str], &str); 6] = [
            (&["-u", "-X", "dev", "/home/user/app.py", "-m"], "app.py"),
            (&["-W", "ignore", "-m", "http.server", "8000"], "http.server"),
            (&["-c", "import app"], "python3.12"),
            (&["-"], "python3.12"),
            (&["-m"], "python3.12"),
            (&[], "python3.12"),
        ];
        for (arguments, expected) in cases {
            let command_line = [&["/usr/bin/python3.12"][..], arguments].concat();
            assert_eq!(name(&command_line).as_deref(), Some(expected), "{arguments:?}");
        }
        assert_eq!(name(&["micropython", "app.py"]).as_deref(), Some("app.py"));
        assert_eq!(name(&["pythonic", "app.py"]).as_deref(), Some("pythonic"));
    }

    #[test]
    fn the_parent_is_found_behind_any_name() {
        let firefox = "4242 (firefox) S 4200 4242 0 -1";
        assert_eq!(short_name_and_parent(firefox), Some(("firefox", 4200)));
        assert_eq!(short_name_and_parent("7 (a) S 1 (b) c) R 66 7 0"), Some(("a) S 1 (b) c", 66)));
        assert_eq!(short_name_and_parent(""), None);
    }

    fn table(processes: &[(u32, u32)]) -> ProcessTable {
        let process =
            |&(id, parent)| Process { id, parent, short_name: String::new(), command_line: Vec::new() };
        ProcessTable(processes.iter().map(process).collect())
    }

    #[test]
    fn a_family_has_no_brothers() {
        let table = table(&[(1, 0), (10, 1), (11, 10), (12, 10), (20, 11), (21, 20), (30, 12)]);
        assert_eq!(table.family(11), [11, 20, 21, 10, 1, 0]);
        assert_eq!(table.with_descendants(vec![12, 20]), [12, 20, 30, 21]);
        assert_eq!(table.family(99), [99]);
    }

    #[test]
    fn a_circle_ends_the_search() {
        let table = table(&[(5, 6), (6, 5)]);
        assert_eq!(table.with_descendants(vec![5]), [5, 6]);
        assert_eq!(table.family(5).len(), 4);
    }
}
