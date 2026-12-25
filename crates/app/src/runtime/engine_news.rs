//! What the user learns about the recognition: loading, crashes, restarts.

use std::sync::{Arc, Mutex};

use tool_core::mutex::lock;
use tool_core::speech::{EngineEvent, EngineListener, LoadReport};
use tool_core::tray::BalloonKind;

use super::Context;
use super::message::{Message, tell};
use crate::console::Color;

pub(super) struct EngineNews {
    context: Context,
    beam_size: u32,
    /// The last line about a download.
    download: Mutex<String>,
}

impl EngineNews {
    pub(super) fn new(context: &Context, beam_size: u32) -> Self {
        Self { context: context.clone(), beam_size, download: Mutex::default() }
    }

    pub(super) fn listener(self: &Arc<Self>) -> EngineListener {
        let news = Arc::clone(self);
        Arc::new(move |event| news.tell(event))
    }

    fn tell(&self, event: EngineEvent) {
        if self.context.stopping.is_stopped() {
            // The recognition ends together with the program. That is no news.
            return;
        }
        match event {
            EngineEvent::Downloading { file, done, total } => self.report_download(&file, done, total),
            EngineEvent::Loading { model, device, compute } => {
                let device = device.name();
                self.print(Color::Yellow, &format!("Loading model '{model}' on {device} ({compute})..."));
            }
            EngineEvent::Fallback { reason } => {
                self.log_error(&format!("CUDA unusable ({reason}); falling back to CPU int8."));
                self.print(Color::Red, &format!("CUDA unusable ({reason}); using CPU."));
            }
            EngineEvent::Crashed { reason } => {
                self.log_error(&format!("{reason}; restarting"));
                self.print(Color::Red, &format!("Recognition failed: {reason}; restarting."));
                self.show_balloon(
                    &format!("Recognition failed: {reason}, restarting..."),
                    BalloonKind::Warning,
                );
            }
            EngineEvent::Restarted(report) => self.report_ready(&report),
            EngineEvent::GaveUp { reason } => {
                self.log_error(&format!("restart budget exceeded: {reason}"));
                self.print(Color::Red, &format!("Recognition failed: {reason}; giving up."));
                self.show_balloon(
                    "The speech recognition keeps failing. Restart Whisper; activity.log says why.",
                    BalloonKind::Error,
                );
                tell(&self.context.messages, Message::EngineGaveUp);
            }
        }
    }

    pub(super) fn report_ready(&self, report: &LoadReport) {
        self.print(Color::Yellow, "Model loaded successfully.");
        self.context.feedback.log.info(&format!(
            "MODEL_READY  | model={} device={} compute={} beam={} load={:.2}s warmup={:.2}s",
            report.model,
            report.device.name(),
            report.compute,
            self.beam_size,
            report.load.as_secs_f64(),
            report.warm_up.as_secs_f64(),
        ));
        self.print(Color::Green, "Model ready!");
    }

    /// The news come much more often. Steps of ten percent are enough for the console.
    fn report_download(&self, file: &str, done: u64, total: u64) {
        let percent = done.saturating_mul(10).checked_div(total).unwrap_or(0) * 10;
        let line = format!("Downloading {file}: {percent}% of {} MB", total.div_ceil(1_000_000));
        let mut last = lock(&self.download);
        if *last != line {
            self.print(Color::Yellow, &line);
            *last = line;
        }
    }

    fn print(&self, color: Color, text: &str) {
        self.context.feedback.console.print(color, text);
    }

    fn log_error(&self, text: &str) {
        self.context.feedback.log.error(&format!("MODEL_ERROR  | {text}"));
    }

    fn show_balloon(&self, text: &str, kind: BalloonKind) {
        self.context.tray.balloon("Whisper", text, kind);
    }
}
