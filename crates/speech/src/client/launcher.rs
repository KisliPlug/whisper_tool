//! The first start: which device, which program and which model file.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tool_core::speech::{Device, EngineEvent, EngineLauncher, EngineListener, LoadedEngine, StartFailure};
use tool_core::stop_switch::StopSwitch;
use tool_os::error_text;

use super::connection::Connection;
use super::engine::ProcessEngine;
use super::loading::{LoadFailure, LoadPlan, ReadyEngine};
use super::process::ErrorLog;
use super::settings::Settings;
use super::supervisor::Supervisor;
use super::{EngineOptions, EnginePrograms};
use crate::models::{ComputeType, Model, ModelStore, PublishedFile, silence_model};
use crate::protocol::{Arguments, FailureKind};

/// Starts the recognition in a process of its own.
pub struct EngineProcessLauncher {
    programs: EnginePrograms,
    /// Name from the configuration.
    model: String,
    settings: Settings,
    store: ModelStore,
    errors: ErrorLog,
    has_graphics_driver: fn() -> bool,
}

#[derive(Clone, Copy)]
struct Attempt {
    device: Device,
    compute_type: ComputeType,
}

/// A model file on the disk.
struct Weights {
    path: PathBuf,
    /// The word for its number format in log lines.
    compute: &'static str,
    /// `None` for a file of the user. Nobody knows what it should contain.
    published: Option<PublishedFile>,
}

/// What belongs to one call of `launch`.
struct Launch<'a> {
    stop: &'a StopSwitch,
    listener: &'a EngineListener,
    connection: &'a Connection,
}

impl EngineLauncher for EngineProcessLauncher {
    fn launch(&self, stop: &StopSwitch, listener: EngineListener) -> Result<LoadedEngine, StartFailure> {
        let connection = Arc::new(Connection::new());
        let is_launching = connect(stop, &connection);
        let loaded = self.load(&Launch { stop, listener: &listener, connection: &connection });
        // The switch ends this call, not the engine that comes out of it.
        is_launching.store(false, Ordering::SeqCst);
        let loaded = if stop.is_stopped() { Err(StartFailure::Stopped) } else { loaded };
        let (plan, engine) = loaded.inspect_err(|_| connection.stop())?;

        let report = engine.report.clone();
        let reload = Box::new(move |connection: &Connection| plan.run(connection));
        let supervisor = Supervisor::new(Arc::clone(&connection), listener, reload);
        supervisor.start(engine).map_err(|error| StartFailure::Failed(error_text(&error)))?;
        let engine = ProcessEngine { connection, languages: self.settings.languages.clone() };
        Ok(LoadedEngine { engine: Arc::new(engine), report })
    }
}

/// Lets the switch stop the connection as long as the flag is set.
fn connect(stop: &StopSwitch, connection: &Arc<Connection>) -> Arc<AtomicBool> {
    let is_launching = Arc::new(AtomicBool::new(true));
    let (flag, connection) = (Arc::clone(&is_launching), Arc::clone(connection));
    stop.on_stop(move || {
        if flag.load(Ordering::SeqCst) {
            connection.stop();
        }
    });
    is_launching
}

impl EngineProcessLauncher {
    /// Checks the options. Nothing is loaded yet.
    pub fn new(options: EngineOptions, store: ModelStore) -> Result<Self, StartFailure> {
        let settings = Settings::check(&options).map_err(StartFailure::Invalid)?;
        Ok(Self {
            programs: options.programs,
            model: options.model,
            settings,
            store,
            errors: ErrorLog::new(options.error_log),
            has_graphics_driver,
        })
    }

    /// Starts the process on the best device that works.
    fn load(&self, launch: &Launch<'_>) -> Result<(LoadPlan, ReadyEngine), StartFailure> {
        let silence_model = self.store.fetch(&silence_model(), launch.stop, launch.listener)?;
        let mut compute_type = self.settings.compute_type;
        if self.settings.tries_cuda {
            match self.load_on(Attempt { device: Device::Cuda, compute_type }, &silence_model, launch) {
                Err(LoadFailure::Failed { kind: FailureKind::Device, reason }) => {
                    (launch.listener)(EngineEvent::Fallback { reason });
                }
                result => return result.map_err(StartFailure::from),
            }
            // The format has been chosen for the graphics card. Large ones are slow on the processor.
            compute_type = ComputeType::Int8;
        }
        self.load_on(Attempt { device: Device::Cpu, compute_type }, &silence_model, launch)
            .map_err(StartFailure::from)
    }

    fn load_on(
        &self,
        Attempt { device, compute_type }: Attempt,
        silence_model: &Path,
        launch: &Launch<'_>,
    ) -> Result<(LoadPlan, ReadyEngine), LoadFailure> {
        let program = match device {
            Device::Cuda => self.programs.cuda.as_ref(),
            Device::Cpu => Some(&self.programs.cpu),
        };
        let program = program.ok_or_else(|| LoadFailure::device("the program for it is missing".into()))?;
        let Weights { path, compute, published } = self.weights(Attempt { device, compute_type }, launch)?;
        if launch.stop.is_stopped() {
            return Err(LoadFailure::Stopped);
        }
        (launch.listener)(EngineEvent::Loading {
            model: self.model.clone(),
            device,
            compute: compute.to_owned(),
        });
        let plan = LoadPlan {
            program: program.clone(),
            arguments: Arguments {
                model: path,
                silence_model: silence_model.to_owned(),
                beam_size: self.settings.beam_size,
            },
            model: self.model.clone(),
            device,
            compute,
            errors: self.errors.clone(),
        };
        match plan.run(launch.connection) {
            Ok(engine) => Ok((plan, engine)),
            Err(failure) => Err(self.examine(failure, published.as_ref(), launch.stop)),
        }
    }

    /// Finds the model file, or downloads it.
    fn weights(
        &self,
        Attempt { device, compute_type }: Attempt,
        launch: &Launch<'_>,
    ) -> Result<Weights, LoadFailure> {
        let model = match &self.settings.model {
            Model::Published(model) => model,
            Model::Own(path) => {
                return Ok(Weights { path: path.clone(), compute: "custom", published: None });
            }
        };
        let choice = model.weights(compute_type, device);
        let wanted = choice.wanted;
        // Without a graphics card nobody shall wait for gigabytes that are of no use.
        if device == Device::Cuda && self.store.find(&wanted.file).is_none() && !(self.has_graphics_driver)()
        {
            return Err(LoadFailure::device("no NVIDIA driver is installed".to_owned()));
        }
        let failure = match self.store.fetch(&wanted.file, launch.stop, launch.listener) {
            Ok(path) => {
                return Ok(Weights { path, compute: wanted.compute, published: Some(wanted.file) });
            }
            Err(failure) => failure,
        };
        let found = choice.substitute.and_then(|weights| Some((self.store.find(&weights.file)?, weights)));
        match (failure, found) {
            (StartFailure::Failed(reason), Some((path, weights))) => {
                self.errors.note(&format!("{reason}. {} is used instead", path.display()));
                Ok(Weights { path, compute: weights.compute, published: Some(weights.file) })
            }
            (failure, _) => Err(failure.into()),
        }
    }

    /// Finds out whether a damaged file was the reason, so that the graphics card does not get the blame.
    fn examine(
        &self,
        failure: LoadFailure,
        weights: Option<&PublishedFile>,
        stop: &StopSwitch,
    ) -> LoadFailure {
        let LoadFailure::Failed { kind, reason } = failure else { return failure };
        let damage = match kind {
            FailureKind::Device => None,
            FailureKind::SilenceModel => Some(self.store.discard(&silence_model())),
            FailureKind::Input | FailureKind::Load => {
                weights.and_then(|file| self.store.check_content(file, stop).err())
            }
        };
        match (damage, kind) {
            (Some(damage), _) => LoadFailure::input(damage),
            (None, FailureKind::Load) => LoadFailure::device(reason),
            (None, _) => LoadFailure::Failed { kind, reason },
        }
    }
}

/// No program can use an NVIDIA card without its driver.
fn has_graphics_driver() -> bool {
    if cfg!(windows) {
        // Without the variable nothing is known, so it is worth a try.
        env::var_os("SystemRoot").is_none_or(|root| Path::new(&root).join("System32/nvcuda.dll").exists())
    } else {
        Path::new("/proc/driver/nvidia/version").exists()
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::sync::Mutex;

    use tempfile::TempDir;
    use tool_core::speech::LanguageRequest;

    use super::*;
    use crate::models::Unreachable;

    fn options(device: &str) -> EngineOptions {
        EngineOptions {
            programs: EnginePrograms { cuda: Some("no cuda program".into()), cpu: "no cpu program".into() },
            model: "tiny".into(),
            device: device.into(),
            compute_type: "float16".into(),
            beam_size: 5,
            language: None,
            allowed_languages: Vec::new(),
            command_language: LanguageRequest::Configured,
            error_log: None,
        }
    }

    /// The small file for the processor is there. The large one for the graphics card is not.
    fn launcher(folder: &TempDir, has_graphics_driver: fn() -> bool) -> EngineProcessLauncher {
        for (name, bytes) in [("ggml-silero-v6.2.0.bin", 885_098), ("ggml-tiny-q8_0.bin", 43_537_433)] {
            File::create(folder.path().join(name)).unwrap().set_len(bytes).unwrap();
        }
        let store = ModelStore::new(folder.path().to_owned(), Arc::new(Unreachable));
        let launcher = EngineProcessLauncher::new(options("auto"), store).unwrap();
        EngineProcessLauncher { has_graphics_driver, ..launcher }
    }

    fn fail(launcher: &EngineProcessLauncher, stop: &StopSwitch) -> (StartFailure, Vec<EngineEvent>) {
        let events: Arc<Mutex<Vec<EngineEvent>>> = Arc::default();
        let seen = Arc::clone(&events);
        let failure = launcher.launch(stop, Arc::new(move |event| seen.lock().unwrap().push(event)));
        let events = events.lock().unwrap().clone();
        (failure.err().unwrap(), events)
    }

    #[test]
    fn without_a_graphics_card_nothing_is_downloaded_for_it() {
        let folder = tempfile::tempdir().unwrap();
        let (failure, events) = fail(&launcher(&folder, || false), &StopSwitch::new());
        let expected = [
            EngineEvent::Fallback { reason: "no NVIDIA driver is installed".into() },
            EngineEvent::Loading { model: "tiny".into(), device: Device::Cpu, compute: "int8".into() },
        ];
        assert_eq!(events, expected);
        assert!(failure.to_string().starts_with("no cpu program cannot be started: "), "{failure}");
    }

    #[test]
    fn a_failed_download_is_no_reason_to_use_the_processor() {
        let folder = tempfile::tempdir().unwrap();
        let (failure, events) = fail(&launcher(&folder, || true), &StopSwitch::new());
        assert!(matches!(events.as_slice(), [EngineEvent::Downloading { done: 0, .. }]), "{events:?}");
        assert!(failure.to_string().starts_with("ggml-tiny.bin cannot be downloaded ("), "{failure}");
    }

    #[test]
    fn nothing_starts_after_the_stop() {
        let folder = tempfile::tempdir().unwrap();
        let stop = StopSwitch::new();
        stop.stop();
        assert_eq!(fail(&launcher(&folder, || false), &stop).0, StartFailure::Stopped);
    }

    #[test]
    fn a_wrong_option_is_found_before_anything_is_loaded() {
        let store = ModelStore::new(PathBuf::new(), Arc::new(Unreachable));
        let failure = EngineProcessLauncher::new(options("gpu"), store).err().unwrap();
        let expected = r#"device: expected auto, cuda or cpu, got "gpu""#;
        assert_eq!(failure, StartFailure::Invalid(expected.into()));
    }
}
