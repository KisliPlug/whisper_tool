//! Keys, screen and running programs on Windows.

use std::path::Path;
use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::hotkey_event::Mode;
use tool_core::insertion::InsertOptions;
use tool_core::process_target::ProcessKiller;
use tool_core::screen::ScreenshotSource;
use tool_os::error_text;
use tool_screen::VideoPorts;
use tool_windows::hotkey::{HotkeySet, start_poller};
use whisper_tool::runtime::platform::{EndCall, KeyListener, KeySource};

pub(crate) struct Desktop;

impl Desktop {
    pub(crate) fn keys(&self, options: &InsertOptions, _log: Arc<dyn ActivityLog>) -> Box<dyn KeySource> {
        let mut keys = HotkeySet::default();
        keys.reserve_paste_keys(options);
        Box::new(Keyboard(keys))
    }

    pub(crate) fn screenshots(&self, log: Arc<dyn ActivityLog>) -> Arc<dyn ScreenshotSource> {
        Arc::from(tool_capture::screenshot_source(log))
    }

    pub(crate) fn video(&self) -> Option<VideoPorts> {
        Some(VideoPorts {
            picker: Arc::from(tool_capture::region_picker()),
            capture: Arc::from(tool_capture::region_capture()),
            border: Arc::from(tool_capture::region_border()),
        })
    }

    pub(crate) fn process_killer(&self, installation: &Path) -> Arc<dyn ProcessKiller> {
        Arc::from(tool_windows::process_killer(installation.to_owned()))
    }
}

struct Keyboard(HotkeySet);

impl KeySource for Keyboard {
    fn bind(&mut self, key: &str, mode: Mode) -> Result<usize, String> {
        self.0.bind(key, mode).map_err(|error| error.to_string())
    }

    fn start(self: Box<Self>, listener: KeyListener) -> Result<EndCall, String> {
        let poller = start_poller(self.0, listener).map_err(|error| error_text(&error))?;
        Ok(Box::new(|| poller.stop()))
    }
}
