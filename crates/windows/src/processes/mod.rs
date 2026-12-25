//! Ending programs by their name.

mod process_table;
mod system;

use std::io;
use std::path::PathBuf;

use tool_core::process_target::{ProcessKiller, ProcessTarget};

use crate::system_calls::SystemCalls;
use process_table::{Process, ProcessTable};

/// `installation` is the folder with all programs of this application.
pub fn process_killer(installation: PathBuf) -> Box<dyn ProcessKiller> {
    Box::new(NamedProcessKiller { system: SystemCalls, own_id: std::process::id(), installation })
}

trait ProcessCalls {
    fn running(&self) -> io::Result<Vec<Process>>;

    /// Ends these processes in this order, without asking them. Returns the numbers of those that are gone
    /// afterwards.
    fn end(&self, processes: &[&Process]) -> Vec<u32>;
}

/// Never ends anything that belongs to this program, also not as a part of something else.
struct NamedProcessKiller<S> {
    system: S,
    own_id: u32,
    installation: PathBuf,
}

impl<S: ProcessCalls + Send + Sync> ProcessKiller for NamedProcessKiller<S> {
    fn kill_matching(&self, target: &ProcessTarget) -> io::Result<Vec<String>> {
        let table = ProcessTable(self.system.running()?);
        let spared = table.installation(self.own_id, &self.installation);
        let mut matches = table.matches(target, &spared);
        let gone = self.system.end(&table.trees(&matches, &spared));
        matches.retain(|process| gone.contains(&process.id));
        Ok(matches.into_iter().map(|process| process.name.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    const OWN_ID: u32 = 200;

    struct FakeSystem {
        processes: Vec<Process>,
        protected: Vec<u32>,
        ended: Mutex<Vec<u32>>,
    }

    impl ProcessCalls for FakeSystem {
        fn running(&self) -> io::Result<Vec<Process>> {
            Ok(self.processes.clone())
        }

        fn end(&self, processes: &[&Process]) -> Vec<u32> {
            let ids = processes.iter().map(|process| process.id);
            let gone: Vec<u32> = ids.filter(|id| !self.protected.contains(id)).collect();
            self.ended.lock().unwrap().extend(&gone);
            gone
        }
    }

    /// A process that has started in the order of its number.
    fn process(id: u32, parent: u32, program: &str) -> Process {
        let (_, name) = program.rsplit_once('\\').unwrap();
        let (name, program) = (name.to_owned(), Some(format!("{program}.exe").into()));
        Process { id, parent, name, started: Some(id.into()), program }
    }

    /// Returns the reported names, and the numbers of all processes that have been ended.
    fn kill(target: &str, processes: &[Process], protected: &[u32]) -> (Vec<String>, Vec<u32>) {
        let system = FakeSystem {
            processes: processes.to_vec(),
            protected: protected.to_vec(),
            ended: Mutex::default(),
        };
        let killer = NamedProcessKiller { system, own_id: OWN_ID, installation: r"C:\Tool".into() };
        let names = killer.kill_matching(&ProcessTarget::new(target).unwrap()).unwrap();
        (names, killer.system.ended.into_inner().unwrap())
    }

    #[test]
    fn matches_are_reported_by_name_and_number() {
        let processes = [
            process(10, 1, r"C:\Windows\notepad"),
            process(3, 1, r"C:\Next\NotepadNext"),
            process(8, 1, r"C:\Windows\Notepad"),
            process(4, 1, r"C:\Windows\note"),
        ];
        let (names, ended) = kill("notepad", &processes, &[]);
        assert_eq!(names, ["Notepad", "notepad", "NotepadNext"]);
        assert_eq!(ended, [10, 8, 3]);
        assert_eq!(kill("nothing", &processes, &[]), (Vec::new(), Vec::new()));
    }

    #[test]
    fn own_processes_survive_task_kill() {
        let processes = [
            process(100, 1, r"C:\Windows\explorer"),
            process(150, 100, r"C:\Tool\bin\whisper"),
            process(OWN_ID, 150, r"C:\TOOL\bin\whisper"),
            process(210, OWN_ID, r"C:\Tool\bin\engine\whisper-engine"),
            process(220, 210, r"C:\Windows\conhost"),
            process(230, OWN_ID, r"C:\Programs\FFmpeg"),
            process(300, 100, r"C:\Tools\whisper-notes"),
            process(310, 300, r"C:\Programs\ffmpeg"),
        ];
        let (names, ended) = kill("whisper", &processes, &[]);
        assert_eq!((names, ended), (vec!["whisper-notes".to_owned()], vec![310, 300]));
        // Nor do they end with the program that they were started from.
        assert_eq!(kill("explorer", &processes, &[]).1, [310, 300, 100]);
        assert_eq!(kill("ffmpeg", &processes, &[]).1, [310]);
        assert_eq!(kill("conhost", &processes, &[]), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_program_that_was_opened_for_the_user_is_not_spared() {
        let processes =
            [process(OWN_ID, 1, r"C:\Tool\bin\whisper"), process(240, OWN_ID, r"C:\Windows\notepad")];
        assert_eq!(kill("notepad", &processes, &[]).1, [240]);
        assert_eq!(kill("whisper", &processes, &[]), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_match_that_ends_with_another_match_is_reported_too() {
        let processes = [
            process(20, 1, r"C:\Browser\browser"),
            process(21, 20, r"C:\Browser\browser"),
            process(22, 21, r"C:\Browser\crash-reporter"),
            process(23, 22, r"C:\Browser\browser"),
        ];
        let (names, ended) = kill("browser", &processes, &[]);
        assert_eq!(names, ["browser"; 3]);
        assert_eq!(ended, [23, 22, 21, 20]);
    }

    #[test]
    fn only_what_is_gone_is_reported() {
        let processes = [process(20, 1, r"C:\A\service"), process(21, 1, r"C:\A\Service-Host")];
        assert_eq!(kill("service", &processes, &[20]).0, ["Service-Host"]);
    }

    #[test]
    fn a_number_that_is_used_again_does_not_make_a_parent() {
        let orphan = process(20, 30, r"C:\A\orphan");
        let mut unknown = process(40, 30, r"C:\A\unknown");
        unknown.started = None;
        let processes = [orphan, process(30, 1, r"C:\A\late"), unknown];
        assert_eq!(kill("late", &processes, &[]).1, [30]);
    }

    /// The numbers are the parents of each other, and nobody can say which one was first.
    #[test]
    fn a_circle_ends_the_search() {
        let mut processes = [process(20, 30, r"C:\A\first"), process(30, 20, r"C:\A\second")];
        processes[1].started = processes[0].started;
        assert_eq!(kill("first", &processes, &[]).1.len(), 2);
    }
}
