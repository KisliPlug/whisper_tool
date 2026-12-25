//! Ending programs by their name.

use std::io;
use std::path::PathBuf;

use tool_core::process_target::{ProcessKiller, ProcessTarget};

use crate::process_table::ProcessTable;
use crate::signals::end_process;

pub fn process_killer() -> Box<dyn ProcessKiller> {
    Box::new(NamedProcessKiller::new("/proc".into(), std::process::id(), end_process))
}

/// Ends the programs that it finds in a folder with the structure of `/proc`.
pub struct NamedProcessKiller<E> {
    folder: PathBuf,
    own_id: u32,
    end: E,
}

impl<E: Fn(u32) -> io::Result<()>> NamedProcessKiller<E> {
    /// `end` ends the process with a number at once.
    pub fn new(folder: PathBuf, own_id: u32, end: E) -> Self {
        Self { folder, own_id, end }
    }
}

impl<E: Fn(u32) -> io::Result<()> + Send + Sync> ProcessKiller for NamedProcessKiller<E> {
    /// Also spares the programs that this one was started from, for example its terminal.
    fn kill_matching(&self, target: &ProcessTarget) -> io::Result<Vec<String>> {
        let table = ProcessTable::read(&self.folder)?;
        let spared = table.family(self.own_id);
        let (mut names, mut ended) = (Vec::new(), Vec::new());
        for process in table.processes() {
            let Some(name) = process.name().filter(|name| name.contains(target.as_str())) else { continue };
            // The end is refused for programs of other users. Then their children go on as well.
            if !spared.contains(&process.id) && (self.end)(process.id).is_ok() {
                names.push(name);
                ended.push(process.id);
            }
        }
        let matches = ended.len();
        for id in table.with_descendants(ended).split_off(matches) {
            if !spared.contains(&id) {
                // Many of them end by themselves together with their parent.
                let _ = (self.end)(id);
            }
        }
        Ok(names)
    }
}
