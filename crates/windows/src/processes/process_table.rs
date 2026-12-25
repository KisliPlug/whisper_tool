//! The running programs and who has started them.

use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use tool_core::process_target::ProcessTarget;

/// The system does not tell everything about its own processes and about those of other users.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Process {
    pub(super) id: u32,
    /// The number of the process that has started this one. It may have ended long ago.
    pub(super) parent: u32,
    /// The file name of the program without `.exe`.
    pub(super) name: String,
    /// Greater numbers are later.
    pub(super) started: Option<u64>,
    pub(super) program: Option<PathBuf>,
}

impl Process {
    /// Numbers are used again: a process with the number of the parent can be a later one.
    fn is_child_of(&self, other: &Self) -> bool {
        self.parent == other.id && other.started.is_some() && self.started >= other.started
    }

    fn is_below(&self, folder: &Path) -> bool {
        let Some(program) = &self.program else { return false };
        let mut parts = program.components();
        folder.components().all(|expected| {
            parts.next().is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(expected.as_os_str()))
        })
    }

    fn is_ffmpeg_of(&self, other: &Self) -> bool {
        self.name.eq_ignore_ascii_case("ffmpeg") && self.is_child_of(other)
    }
}

pub(super) struct ProcessTable(pub(super) Vec<Process>);

impl ProcessTable {
    /// The numbers of all processes that belong to this installation, whatever their names are.
    ///
    /// These are the process with this number, its ffmpeg, all programs from the folder, and what those have
    /// started. What the first one has started can belong to the user, for example the Notepad for a log.
    pub(super) fn installation(&self, own_id: u32, folder: &Path) -> Vec<u32> {
        let Some(own) = self.0.iter().find(|process| process.id == own_id) else { return vec![own_id] };
        let belongs = |process: &&Process| process.is_below(folder) || process.is_ffmpeg_of(own);
        let (own_program, tools): (Vec<_>, Vec<_>) =
            self.0.iter().filter(belongs).partition(|process| process.name.eq_ignore_ascii_case(&own.name));
        let processes = own_program.into_iter().chain(self.with_descendants(tools));
        processes.map(|process| process.id).chain([own_id]).collect()
    }

    /// The processes whose names contain the target, in the order of their names.
    pub(super) fn matches(&self, target: &ProcessTarget, spared: &[u32]) -> Vec<&Process> {
        let name = |process: &Process| process.name.to_lowercase();
        let is_match =
            |process: &&Process| name(process).contains(target.as_str()) && !spared.contains(&process.id);
        let mut matches: Vec<_> = self.0.iter().filter(is_match).collect();
        matches.sort_by_cached_key(|process| (name(process), process.id));
        matches
    }

    /// These processes and everything that they have started, children before their parents.
    pub(super) fn trees<'a>(&'a self, roots: &[&'a Process], spared: &[u32]) -> Vec<&'a Process> {
        let mut processes = self.with_descendants(roots.to_vec());
        processes.retain(|process| !spared.contains(&process.id));
        // Among the roots a child can stand before its parent, but it never starts before it.
        processes.reverse();
        processes.sort_by_key(|process| Reverse(process.started));
        processes
    }

    /// Parents stand before their children.
    fn with_descendants<'a>(&'a self, mut processes: Vec<&'a Process>) -> Vec<&'a Process> {
        let mut position = 0;
        while let Some(&parent) = processes.get(position) {
            for child in self.0.iter().filter(|process| process.is_child_of(parent)) {
                if processes.iter().all(|known| known.id != child.id) {
                    processes.push(child);
                }
            }
            position += 1;
        }
        processes
    }
}
