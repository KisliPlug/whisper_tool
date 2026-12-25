//! The clipboard through `wl-copy`, `xclip` or `xsel`.
//!
//! On Linux the program that has copied something has to stay alive to hand it out. These tools leave a
//! process of their own in the background for that, so the content outlives this program.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use std::{env, fs, io};

use tool_core::clipboard::Clipboard;
use tool_core::mutex::lock;
use tool_os::command::{CommandRunner, SystemCommands};
use tool_os::error_text;

use crate::tool_call::{ToolCall, try_in_turn};

const TEXT_LIMIT: Duration = Duration::from_secs(2);
const PICTURE_LIMIT: Duration = Duration::from_secs(5);

/// Works only under Wayland. The others also work there, through its bridge to X11.
const WL_COPY: &str = "wl-copy";

const TEXT_TOOLS: [ToolCall<'static>; 3] = [
    ToolCall { program: WL_COPY, arguments: &[], timeout: TEXT_LIMIT },
    ToolCall { program: "xclip", arguments: &["-selection", "clipboard"], timeout: TEXT_LIMIT },
    ToolCall { program: "xsel", arguments: &["--clipboard", "--input"], timeout: TEXT_LIMIT },
];

const PICTURE_TOOLS: [ToolCall<'static>; 2] = [
    ToolCall { program: WL_COPY, arguments: &["--type", "image/png"], timeout: PICTURE_LIMIT },
    ToolCall {
        program: "xclip",
        arguments: &["-selection", "clipboard", "-t", "image/png"],
        timeout: PICTURE_LIMIT,
    },
];

const NO_TEXT_TOOL: &str = "no clipboard backend: install wl-copy (Wayland) or xclip or xsel (X11)";
const NO_PICTURE_TOOL: &str = "no image-clipboard backend: install wl-copy (Wayland) or xclip (X11)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayServer {
    Wayland,
    X11,
}

impl DisplayServer {
    fn current() -> Self {
        Self::from_wayland_display(env::var_os("WAYLAND_DISPLAY").as_deref())
    }

    /// Takes the value of the variable `WAYLAND_DISPLAY`, which names the connection to the compositor.
    pub fn from_wayland_display(value: Option<&OsStr>) -> Self {
        if value.is_some_and(|name| !name.is_empty()) { Self::Wayland } else { Self::X11 }
    }
}

/// The program needs exactly one: whoever pastes a text reserves it, so that nothing else can be copied
/// before the text has arrived.
pub struct SystemClipboard {
    commands: Arc<dyn CommandRunner>,
    display: DisplayServer,
    reservation: Mutex<()>,
}

impl SystemClipboard {
    pub fn new() -> Self {
        Self::with_commands(Arc::new(SystemCommands), DisplayServer::current())
    }

    pub fn with_commands(commands: Arc<dyn CommandRunner>, display: DisplayServer) -> Self {
        Self { commands, display, reservation: Mutex::new(()) }
    }

    /// Waits until nobody else uses the clipboard and keeps the others away while the result lives.
    pub(crate) fn reserve(&self) -> ReservedClipboard<'_> {
        // The lock protects no data, so the panic of an earlier owner has broken nothing.
        ReservedClipboard { clipboard: self, _guard: lock(&self.reservation) }
    }
}

impl Default for SystemClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipboard for SystemClipboard {
    fn set_text(&self, text: &str) -> io::Result<()> {
        self.reserve().set_text(text)
    }

    /// The files have to be PNG pictures.
    fn set_files(&self, files: &[PathBuf]) -> io::Result<()> {
        let Some(first) = files.first() else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "there is no file to copy"));
        };
        let unreadable = |error| io::Error::other(format!("{}: {}", first.display(), error_text(&error)));
        let picture = fs::read(first).map_err(unreadable)?;
        self.reserve().copy(&picture, &PICTURE_TOOLS, NO_PICTURE_TOOL)
    }
}

pub(crate) struct ReservedClipboard<'a> {
    clipboard: &'a SystemClipboard,
    _guard: MutexGuard<'a, ()>,
}

impl ReservedClipboard<'_> {
    pub(crate) fn set_text(&self, text: &str) -> io::Result<()> {
        self.copy(text.as_bytes(), &TEXT_TOOLS, NO_TEXT_TOOL)
    }

    /// The first tool that succeeds wins, and then nobody needs to know what was wrong with the others.
    fn copy(&self, content: &[u8], tools: &[ToolCall<'_>], none_installed: &str) -> io::Result<()> {
        let SystemClipboard { commands, display, .. } = self.clipboard;
        let suitable =
            tools.iter().filter(|tool| *display == DisplayServer::Wayland || tool.program != WL_COPY);
        let attempts = try_in_turn(&**commands, suitable, |tool| tool.feed(&**commands, content));
        attempts.into_result(none_installed).map_err(io::Error::other)
    }
}
