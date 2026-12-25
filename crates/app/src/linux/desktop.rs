//! Keys, screen and running programs on Linux.

use std::path::Path;
use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::hotkey_event::Mode;
use tool_core::insertion::InsertOptions;
use tool_core::process_target::ProcessKiller;
use tool_core::screen::ScreenshotSource;
use tool_linux::trigger::{InstanceLock, TriggerDispatcher, TriggerServer};
use tool_screen::VideoPorts;
use whisper_tool::runtime::platform::{EndCall, KeyListener, KeySource};

pub(crate) struct Desktop {
    /// Proof that no other copy uses the socket.
    pub(crate) instance: Arc<InstanceLock>,
}

impl Desktop {
    pub(crate) fn keys(&self, _options: &InsertOptions, log: Arc<dyn ActivityLog>) -> Box<dyn KeySource> {
        let instance = Arc::clone(&self.instance);
        Box::new(Compositor { instance, dispatcher: TriggerDispatcher::new(), log })
    }

    pub(crate) fn screenshots(&self, _log: Arc<dyn ActivityLog>) -> Arc<dyn ScreenshotSource> {
        Arc::from(tool_linux::screenshot_source())
    }

    /// Under Wayland no program may simply watch the screen.
    pub(crate) fn video(&self) -> Option<VideoPorts> {
        None
    }

    pub(crate) fn process_killer(&self, _installation: &Path) -> Arc<dyn ProcessKiller> {
        Arc::from(tool_linux::process_killer())
    }
}

/// The compositor sees the keys and tells us about them through the socket.
struct Compositor {
    instance: Arc<InstanceLock>,
    dispatcher: TriggerDispatcher,
    log: Arc<dyn ActivityLog>,
}

impl KeySource for Compositor {
    fn bind(&mut self, key: &str, mode: Mode) -> Result<usize, String> {
        self.dispatcher.bind(key, mode).map_err(|error| error.to_string())
    }

    fn start(self: Box<Self>, listener: KeyListener) -> Result<EndCall, String> {
        let server = TriggerServer::start(&self.instance, self.dispatcher, listener, self.log)
            .map_err(|error| error.to_string())?;
        Ok(Box::new(|| server.stop()))
    }
}
