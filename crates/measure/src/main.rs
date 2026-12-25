//! Command line of the measurements.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser};
use tool_measure::graphics_memory::Watch;
use tool_measure::recognizer::{Application, OtherProgram, Recognizer};
use tool_measure::report::{Report, Summary, measure};
use tool_measure::{corpus, synthesis};
use tool_os::error_text;

/// Measures how well and how fast speech is recognized.
#[derive(Parser)]
#[command(name = "whisper-measure", version)]
enum Task {
    /// Recognizes the recordings of a corpus and writes a report.
    ///
    /// The report contains everything that was said. It belongs to the recordings and not into the repository.
    Run(Run),
    /// Makes a corpus with spoken commands and terms. Needs `sox` and `espeak-ng`.
    Prepare {
        /// Manifest of the recordings.
        source: PathBuf,
        /// Manifest with the texts, for example `docs/microphone-manifest-template.jsonl`.
        template: PathBuf,
        /// Folder for the new corpus.
        target: PathBuf,
    },
}

#[derive(Args)]
struct Run {
    /// One JSON object in each line, see `docs/microphone-baseline.md`.
    manifest: PathBuf,
    /// JSON file for the results. It must not exist yet.
    report: PathBuf,
    /// Settings to measure instead of the `config.yaml` of the installation.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Another program to measure instead of the application, with its arguments.
    #[arg(last = true, conflicts_with = "config")]
    program: Vec<OsString>,
}

fn main() -> ExitCode {
    let result = match Task::parse() {
        Task::Run(task) => run(&task),
        Task::Prepare { source, template, target } => synthesis::prepare(&source, &template, &target),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

fn run(task: &Run) -> Result<(), String> {
    if task.report.exists() {
        return Err(format!("{} exists already", task.report.display()));
    }
    let clips = corpus::load(&task.manifest)?;
    let memory = Watch::start();
    let mut recognizer = recognizer(task)?;
    let rows = measure(&clips, recognizer.as_mut())?;
    let report = Report {
        recognizer: recognizer.facts(),
        graphics_memory: memory.map(Watch::finish),
        summary: Summary::of(&rows),
        clips: rows,
    };
    write(&report, &task.report)
        .map_err(|error| format!("{}: {}", task.report.display(), error_text(&error)))?;
    println!("{}", report.summary);
    Ok(())
}

fn recognizer(task: &Run) -> Result<Box<dyn Recognizer>, String> {
    Ok(match task.program.split_first() {
        Some((program, arguments)) => Box::new(OtherProgram::start(program, arguments)?),
        None => Box::new(Application::start(task.config.as_deref())?),
    })
}

fn write(report: &Report, path: &Path) -> io::Result<()> {
    let mut file = BufWriter::new(File::create_new(path)?);
    serde_json::to_writer_pretty(&mut file, report)?;
    file.flush()
}
