//! What comes out of a measurement.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Instant;

use serde::Serialize;

use crate::corpus::{Category, Clip};
use crate::graphics_memory::GraphicsMemory;
use crate::recognizer::{Facts, Recognizer};
use crate::score::{Score, missing_terms};
use crate::wave;

/// The first recordings after the start take longer. They are left out.
const WARM_UPS: usize = 3;

#[derive(Debug, Serialize)]
pub struct Report {
    pub recognizer: Facts,
    pub graphics_memory: Option<GraphicsMemory>,
    pub summary: Summary,
    pub clips: Vec<Row>,
}

/// The result of one recording.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub category: Category,
    pub reference: String,
    pub text: String,
    #[serde(flatten)]
    pub score: Score,
    pub terms: usize,
    pub missing_terms: Vec<String>,
    pub audio_seconds: f64,
    /// From the path of the recording to its text.
    pub milliseconds: f64,
}

/// Recognizes all clips, one after the other.
pub fn measure(clips: &[Clip], recognizer: &mut dyn Recognizer) -> Result<Vec<Row>, String> {
    if let Some(speech) = clips.iter().find(|clip| clip.category.is_speech()) {
        for _ in 0..WARM_UPS {
            recognizer.transcribe(speech)?;
        }
    }
    clips.iter().map(|clip| row(clip, recognizer)).collect()
}

fn row(clip: &Clip, recognizer: &mut dyn Recognizer) -> Result<Row, String> {
    let audio_seconds = wave::seconds(&clip.audio)?;
    let start = Instant::now();
    let text = recognizer.transcribe(clip)?;
    let milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    Ok(Row {
        id: clip.id.clone(),
        category: clip.category,
        reference: clip.reference.clone(),
        score: Score::of(&text, clip),
        terms: clip.terms.len(),
        missing_terms: missing_terms(&text, clip),
        text,
        audio_seconds,
        milliseconds,
    })
}

/// So many of all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Share {
    pub count: usize,
    pub of: usize,
}

impl Share {
    fn add(&mut self, count: usize, of: usize) {
        self.count += count;
        self.of += of;
    }
}

impl fmt::Display for Share {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} of {}", self.count, self.of)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub clips: usize,
    pub audio_seconds: f64,
    pub word_errors: BTreeMap<Category, Share>,
    pub missing_terms: Share,
    /// Commands with the right program.
    pub understood_commands: Share,
    /// Commands that would have ended another program.
    pub wrong_programs: usize,
    /// Sentences that only sound like a command, but were taken for one.
    pub false_commands: Share,
    pub silence_with_text: Share,
    pub noise_with_text: Share,
    pub median_ms: f64,
    pub p95_ms: f64,
}

impl Summary {
    pub fn of(rows: &[Row]) -> Self {
        let mut times: Vec<f64> = rows.iter().map(|row| row.milliseconds).collect();
        times.sort_by(f64::total_cmp);
        let mut summary = Self {
            clips: rows.len(),
            audio_seconds: rows.iter().map(|row| row.audio_seconds).sum(),
            median_ms: percentile(&times, 50),
            p95_ms: percentile(&times, 95),
            ..Self::default()
        };
        rows.iter().for_each(|row| summary.add(row));
        summary
    }

    fn add(&mut self, row: &Row) {
        self.missing_terms.add(row.missing_terms.len(), row.terms);
        match &row.score {
            Score::Speech { reference_words, word_errors } => {
                self.word_errors.entry(row.category).or_default().add(*word_errors, *reference_words);
            }
            Score::Command { expected_target: Some(expected), target } => {
                self.understood_commands.add(usize::from(target.as_ref() == Some(expected)), 1);
                self.wrong_programs += usize::from(target.as_ref().is_some_and(|target| target != expected));
            }
            Score::Command { expected_target: None, target } => {
                self.false_commands.add(usize::from(target.is_some()), 1);
            }
            Score::NoSpeech { has_text } => {
                let is_silence = row.category == Category::Silence;
                let share = if is_silence { &mut self.silence_with_text } else { &mut self.noise_with_text };
                share.add(usize::from(*has_text), 1);
            }
        }
    }
}

/// The smallest value that so many percent of all values do not exceed.
fn percentile(sorted: &[f64], percent: usize) -> f64 {
    let rank = (sorted.len() * percent).div_ceil(100);
    sorted.get(rank.saturating_sub(1)).copied().unwrap_or_default()
}

impl fmt::Display for Summary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "{} recordings, {:.0} s", self.clips, self.audio_seconds)?;
        for (category, share) in &self.word_errors {
            let percent = 100.0 * share.count as f64 / share.of.max(1) as f64;
            writeln!(formatter, "{category:?}: {share} words wrong, {percent:.2} %")?;
        }
        writeln!(formatter, "terms: {} missing", self.missing_terms)?;
        writeln!(
            formatter,
            "commands: {} understood, {} with a wrong program, {} similar sentences taken for one",
            self.understood_commands, self.wrong_programs, self.false_commands
        )?;
        writeln!(
            formatter,
            "text without speech: silence {}, noise {}",
            self.silence_with_text, self.noise_with_text
        )?;
        write!(formatter, "time: median {:.0} ms, 95 % within {:.0} ms", self.median_ms, self.p95_ms)
    }
}
