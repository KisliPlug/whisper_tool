//! The speech recognition of this installation.

use std::io::Write;
use std::sync::Arc;

use tool_core::config::Settings;
use tool_core::speech::StartFailure;
use tool_core::stop_switch::StopSwitch;
use tool_speech::models::{ModelSource, ModelStore};
use tool_speech::{EngineProcessLauncher, EnginePrograms};

use crate::folders::Folders;
use crate::http::HttpClient;
use crate::options;

/// Checks the settings. Nothing is loaded yet.
pub fn launcher(
    folders: &Folders,
    settings: &Settings,
    http: Arc<HttpClient>,
) -> Result<EngineProcessLauncher, StartFailure> {
    let (cuda, cpu) = folders.engine_programs();
    let options = options::recognition(settings, EnginePrograms { cuda, cpu });
    let store = ModelStore::new(folders.models.clone(), Arc::new(Downloads(http)));
    EngineProcessLauncher::new(options, store)
}

/// Fetches the speech models from the internet.
struct Downloads(Arc<HttpClient>);

impl ModelSource for Downloads {
    fn download(
        &self,
        address: &str,
        output: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64, u64),
        stop: &StopSwitch,
    ) -> Result<(), String> {
        self.0.download(address, output, on_progress, stop)
    }
}
