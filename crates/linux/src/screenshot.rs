//! Screenshots under Wayland: the user marks a region with `slurp`, and `grim` takes the picture of it.

use std::io::Cursor;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tool_core::mutex::lock;
use tool_core::png_format;
use tool_core::screen::{Rect, ScreenError, Screenshot, ScreenshotSource};
use tool_core::stop_switch::StopSwitch;
use tool_core::text;
use tool_os::command::{CommandError, CommandOutput, CommandRunner, SystemCommands};

use crate::tool_call::{ToolCall, describe_failure};

const SLURP: &str = "slurp";
const GRIM: &str = "grim";
/// The time that the user has for marking.
const SELECTION_LIMIT: Duration = Duration::from_secs(120);
const PICTURE_LIMIT: Duration = Duration::from_secs(10);
/// Anything smaller is a click without dragging, which counts as cancelled.
const SHORTEST_SIDE: u32 = 5;

pub fn screenshot_source() -> Box<dyn ScreenshotSource> {
    Box::new(SlurpAndGrim::new(Arc::new(SystemCommands)))
}

pub struct SlurpAndGrim {
    commands: Arc<dyn CommandRunner>,
    /// Ends the screenshot that is being taken at the moment.
    running: Mutex<Option<StopSwitch>>,
}

impl SlurpAndGrim {
    pub fn new(commands: Arc<dyn CommandRunner>) -> Self {
        Self { commands, running: Mutex::new(None) }
    }

    fn running(&self) -> MutexGuard<'_, Option<StopSwitch>> {
        // The value is replaced in one step, so a panic cannot leave it half changed.
        lock(&self.running)
    }

    fn take_until_stopped(&self, stop: &StopSwitch) -> Result<Option<Screenshot>, ScreenError> {
        self.check_tools()?;
        let Some(geometry) = self.select(stop)? else { return Ok(None) };
        let Some(png) = self.capture(&geometry, stop)? else { return Ok(None) };
        let unreadable = |error| ScreenError::new(format!("{GRIM} made an unreadable picture: {error}"));
        let image = png_format::read(Cursor::new(png)).map_err(unreadable)?;
        // `slurp` measures in units of the compositor, not in pixels, so the real place is not known.
        let region = Rect { x: 0, y: 0, width: image.width, height: image.height };
        Ok(Some(Screenshot { image, region }))
    }

    fn check_tools(&self) -> Result<(), ScreenError> {
        match [SLURP, GRIM].map(|tool| self.commands.is_available(tool)) {
            [true, true] => Ok(()),
            [false, true] => Err(ScreenError::new(format!("{SLURP} is not installed"))),
            [true, false] => Err(ScreenError::new(format!("{GRIM} is not installed"))),
            [false, false] => Err(ScreenError::new(format!("{SLURP} and {GRIM} are not installed"))),
        }
    }

    /// Returns the region in the form that `grim` expects, `None` when the user has cancelled.
    fn select(&self, stop: &StopSwitch) -> Result<Option<String>, ScreenError> {
        let call = ToolCall { program: SLURP, arguments: &["-f", "%x,%y %wx%h"], timeout: SELECTION_LIMIT };
        let output = self.ask(&call, stop)?;
        if stop.is_stopped() || is_cancelled(&output) {
            return Ok(None);
        }
        if !output.succeeded() {
            return Err(ScreenError::new(format!("{SLURP} failed: {}", describe_failure(&output))));
        }
        let geometry = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(Some(geometry).filter(|geometry| is_region(geometry)))
    }

    /// Returns the content of a PNG file, `None` when the screenshot was cancelled in the meantime.
    fn capture(&self, geometry: &str, stop: &StopSwitch) -> Result<Option<Vec<u8>>, ScreenError> {
        let call = ToolCall { program: GRIM, arguments: &["-g", geometry, "-"], timeout: PICTURE_LIMIT };
        let output = self.ask(&call, stop)?;
        if stop.is_stopped() {
            return Ok(None);
        }
        if output.succeeded() && !output.stdout.is_empty() {
            return Ok(Some(output.stdout));
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        let region = text::quoted(geometry);
        Err(ScreenError::new(format!("{GRIM} failed for region {region}: {}", reason.trim())))
    }

    fn ask(&self, call: &ToolCall<'_>, stop: &StopSwitch) -> Result<CommandOutput, ScreenError> {
        let failed = |error: CommandError| ScreenError::new(format!("{} failed: {error}", call.program));
        call.ask_until_stopped(&*self.commands, stop).map_err(failed)
    }
}

impl ScreenshotSource for SlurpAndGrim {
    fn take(&self) -> Result<Option<Screenshot>, ScreenError> {
        let stop = StopSwitch::new();
        *self.running() = Some(stop.clone());
        let screenshot = self.take_until_stopped(&stop);
        *self.running() = None;
        screenshot
    }

    fn cancel(&self) {
        if let Some(stop) = &*self.running() {
            stop.stop();
        }
    }
}

/// `slurp` has the exit code 1 for everything. Without a message nothing is worth reporting; otherwise
/// the message tells for example that this is not a Wayland session.
fn is_cancelled(output: &CommandOutput) -> bool {
    let message = String::from_utf8_lossy(&output.stderr);
    !output.succeeded() && (message.trim().is_empty() || message.contains("selection cancelled"))
}

/// If the size is missing, `grim` will say what is wrong.
fn is_region(geometry: &str) -> bool {
    match size(geometry) {
        Some(sides) => sides.iter().all(|side| *side >= SHORTEST_SIDE),
        None => !geometry.is_empty(),
    }
}

/// Width and height out of `-1920,40 300x400`.
fn size(geometry: &str) -> Option<[u32; 2]> {
    let (_, size) = geometry.split_once(' ')?;
    let (width, height) = size.split_once('x')?;
    Some([width.parse().ok()?, height.parse().ok()?])
}
