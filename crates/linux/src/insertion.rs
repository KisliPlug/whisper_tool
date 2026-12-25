//! Text insertion: the text is copied, then a tool presses the keys that paste it.

use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::insertion::{InsertOptions, InsertOutcome, NotSent, TextOutput, WindowId};
use tool_core::stop_switch::StopSwitch;
use tool_os::command::{CommandRunner, SystemCommands};
use tool_os::error_text;
use tool_os::worker::Worker;

use crate::active_window::ActiveWindow;
use crate::clipboard::SystemClipboard;
use crate::tool_call::{ToolCall, try_in_turn};

/// From the copy to the keys, so that the new content is known everywhere.
const BEFORE_KEYS: Duration = Duration::from_millis(20);
/// From the keys to the next user of the clipboard, so that the window can fetch the text.
const AFTER_KEYS: Duration = Duration::from_millis(50);
const KEYS_LIMIT: Duration = Duration::from_secs(2);
/// How long the end of the program waits for an insertion that has begun.
const PATIENCE_AT_EXIT: Duration = Duration::from_secs(1);

/// Ctrl+V. `wtype` asks the compositor to press the keys, `ydotool` creates a keyboard in the kernel and
/// wants the numbers of the keys: 29 is the left Ctrl, 42 the left Shift, 47 the V.
const PASTE: [ToolCall<'static>; 2] = [
    ToolCall {
        program: "wtype",
        arguments: &["-M", "ctrl", "-P", "v", "-p", "v", "-m", "ctrl"],
        timeout: KEYS_LIMIT,
    },
    ToolCall { program: "ydotool", arguments: &["key", "29:1", "47:1", "47:0", "29:0"], timeout: KEYS_LIMIT },
];

/// Ctrl+Shift+V.
const PASTE_INTO_TERMINAL: [ToolCall<'static>; 2] = [
    ToolCall {
        program: "wtype",
        arguments: &["-M", "ctrl", "-M", "shift", "-P", "v", "-p", "v", "-m", "shift", "-m", "ctrl"],
        timeout: KEYS_LIMIT,
    },
    ToolCall {
        program: "ydotool",
        arguments: &["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"],
        timeout: KEYS_LIMIT,
    },
];

const NO_KEYS: &str = "send_paste_keystroke: neither wtype nor ydotool is available; \
                       text was copied to clipboard, paste manually with Ctrl+V.";

/// The options have no effect here: text always goes through the clipboard, and the window decides about the keys.
pub fn text_output(
    _options: InsertOptions,
    clipboard: Arc<SystemClipboard>,
    log: Arc<dyn ActivityLog>,
) -> Result<Box<dyn TextOutput>, String> {
    let output = ClipboardPaste::start(Arc::new(SystemCommands), clipboard, log)
        .map_err(|error| format!("text insertion cannot start: {}", error_text(&error)))?;
    Ok(Box::new(output))
}

/// Pastes on a thread of its own, one text after another.
pub struct ClipboardPaste {
    commands: Arc<dyn CommandRunner>,
    worker: Worker<Job>,
    stopping: StopSwitch,
}

struct Job {
    text: String,
    target: Option<WindowId>,
    reply: Sender<InsertOutcome>,
}

impl ClipboardPaste {
    pub fn start(
        commands: Arc<dyn CommandRunner>,
        clipboard: Arc<SystemClipboard>,
        log: Arc<dyn ActivityLog>,
    ) -> io::Result<Self> {
        let stopping = StopSwitch::new();
        let paster = Paster { commands: Arc::clone(&commands), clipboard, log, stopping: stopping.clone() };
        let worker = Worker::start("text-insertion", PATIENCE_AT_EXIT, move |job: Job| {
            // It fails only when nobody waits for the outcome.
            let _ = job.reply.send(paster.insert(&job.text, job.target));
        })?;
        Ok(Self { commands, worker, stopping })
    }
}

impl TextOutput for ClipboardPaste {
    /// Runs on the thread of the caller: an insertion that is still busy must not delay the next recording.
    fn capture_target(&self) -> Option<WindowId> {
        ActiveWindow::query(&*self.commands).id
    }

    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome {
        let (reply, outcome) = mpsc::channel();
        self.worker.hand_over(Job { text: text.to_owned(), target, reply });
        // There is no answer after the stop and after a panic.
        outcome.recv().unwrap_or_else(|_| InsertOutcome::Failed("the insertion was interrupted".to_owned()))
    }

    fn stop(&self) {
        self.stopping.stop();
        self.worker.stop();
    }
}

impl Drop for ClipboardPaste {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Paster {
    commands: Arc<dyn CommandRunner>,
    clipboard: Arc<SystemClipboard>,
    log: Arc<dyn ActivityLog>,
    stopping: StopSwitch,
}

impl Paster {
    fn insert(&self, text: &str, target: Option<WindowId>) -> InsertOutcome {
        if text.is_empty() {
            return InsertOutcome::Failed("there is no text to insert".to_owned());
        }
        // Reserved until the end: a screenshot that is copied in between would be pasted instead.
        let clipboard = self.clipboard.reserve();
        if let Err(error) = clipboard.set_text(text) {
            let reason = error_text(&error);
            self.log.error(&format!("PASTE_ERROR  | platform paste failed: {reason}"));
            return InsertOutcome::Failed(reason);
        }
        thread::sleep(BEFORE_KEYS);
        match self.paste(target) {
            Ok(()) => InsertOutcome::Sent,
            Err(reason) => InsertOutcome::CopiedOnly(reason),
        }
    }

    /// Presses the keys, but only in the window that the text is meant for.
    fn paste(&self, target: Option<WindowId>) -> Result<(), NotSent> {
        let window = ActiveWindow::query(&*self.commands);
        if target.is_some() && window.id != target {
            self.log.warning("PASTE_WARN   | original target unavailable; text copied");
            return Err(NotSent::TargetLost);
        }
        if self.stopping.is_stopped() {
            self.log.warning("PASTE_WARN   | program is ending; text copied");
            return Err(NotSent::ToolFailed("the program is ending".to_owned()));
        }
        self.press_keys(&window).map_err(NotSent::ToolFailed)?;
        thread::sleep(AFTER_KEYS);
        Ok(())
    }

    fn press_keys(&self, window: &ActiveWindow) -> Result<(), String> {
        let keys = if window.is_terminal() { &PASTE_INTO_TERMINAL } else { &PASTE };
        let attempts = try_in_turn(&*self.commands, keys, |tool| tool.perform(&*self.commands));
        for failure in &attempts.failures {
            self.log.warning(failure);
        }
        if !attempts.succeeded {
            self.log.warning(NO_KEYS);
        }
        attempts.into_result("neither wtype nor ydotool is installed")
    }
}
