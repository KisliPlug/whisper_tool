//! Everything that has to be ended, as far as it has been created.

use std::sync::Arc;
use std::time::Duration;

use tool_core::audio_input::AudioInput;
use tool_core::insertion::TextOutput;
use tool_core::screen::{ExportsAtExit, ScreenControl};
use tool_core::speech::SpeechEngine;

use super::focus_lock::FocusLock;
use super::platform::EndCall;
use super::scheduler::Job;

/// A part of the end that takes care of itself. It may take its time, but not longer than its limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    FocusLock,
    Keys,
    Insertion,
    Audio,
    Screen,
    Engine,
    EndpointMonitor,
}

impl Step {
    /// For the log.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::FocusLock => "focus_lock.restore_if_locked",
            Self::Keys => "hotkey_mgr.stop",
            Self::Insertion => "inserter.shutdown",
            Self::Audio => "audio_recorder.close",
            Self::Screen => "screen.stop",
            Self::Engine => "engine.stop",
            Self::EndpointMonitor => "endpoint_monitor.stop",
        }
    }

    /// Most services promise to end within a second, the editors within two. They get a little more, so that
    /// they can keep the promise on a busy computer.
    pub(super) fn limit(self) -> Duration {
        Duration::from_millis(match self {
            Self::FocusLock => 500,
            Self::Keys | Self::Insertion | Self::Audio | Self::Engine | Self::EndpointMonitor => 1500,
            Self::Screen => 2500,
        })
    }
}

/// Something that the start creates on its own thread.
pub(super) enum Service {
    Engine(Arc<dyn SpeechEngine>),
    Screen(Arc<dyn ScreenControl>),
    EndpointMonitor(EndCall),
}

#[derive(Default)]
pub(super) struct Services {
    pub(super) focus_lock: Option<Arc<FocusLock>>,
    pub(super) keys: Option<EndCall>,
    pub(super) output: Option<Arc<dyn TextOutput>>,
    pub(super) audio: Option<Arc<dyn AudioInput>>,
    screen: Option<Arc<dyn ScreenControl>>,
    engine: Option<Arc<dyn SpeechEngine>>,
    endpoint_monitor: Option<EndCall>,
}

impl Services {
    /// Returns the step that ends the service.
    pub(super) fn add(&mut self, service: Service) -> Step {
        match service {
            Service::Engine(engine) => {
                self.engine = Some(engine);
                Step::Engine
            }
            Service::Screen(screen) => {
                self.screen = Some(screen);
                Step::Screen
            }
            Service::EndpointMonitor(end) => {
                self.endpoint_monitor = Some(end);
                Step::EndpointMonitor
            }
        }
    }

    /// What has to be done in this step. `None` when there is nothing to end.
    pub(super) fn end(&mut self, step: Step, exports: ExportsAtExit) -> Option<Job> {
        match step {
            Step::FocusLock => job(self.focus_lock.take(), FocusLock::restore),
            Step::Keys => self.keys.take(),
            Step::Insertion => job(self.output.take(), |output| output.stop()),
            Step::Audio => job(self.audio.take(), |audio| audio.close()),
            // Stays here: the end has to know how the videos are getting on.
            Step::Screen => job(self.screen.clone(), move |screen| screen.stop(exports)),
            Step::Engine => job(self.engine.take(), |engine| engine.stop()),
            Step::EndpointMonitor => self.endpoint_monitor.take(),
        }
    }

    /// Whether a video is being recorded or saved.
    pub(super) fn is_video_unfinished(&self) -> bool {
        self.screen.as_ref().is_some_and(|screen| {
            let activity = screen.activity();
            activity.recording || activity.exporting
        })
    }
}

fn job<T: ?Sized + Send + Sync + 'static>(
    service: Option<Arc<T>>,
    end: impl FnOnce(&T) + Send + 'static,
) -> Option<Job> {
    service.map(|service| -> Job { Box::new(move || end(&service)) })
}
