//! Types and ports of everything that reads the screen or edits pictures of it.
//!
//! Positions are physical pixels of the virtual desktop, which spans all monitors. They can be negative,
//! because the origin is the corner of the main monitor.

use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Three bytes per pixel, row after row from the top, without padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Why something with the screen did not work, in words for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenError(String);

impl ScreenError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ScreenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ScreenError {}

pub struct Screenshot {
    pub image: RgbImage,
    /// Where on the desktop it was taken.
    pub region: Rect,
}

/// Takes a picture of a region that the user marks.
pub trait ScreenshotSource: Send + Sync {
    /// Returns when the user is done. `None` means cancelled.
    fn take(&self) -> Result<Option<Screenshot>, ScreenError>;

    /// Ends a `take` that waits in another thread, as if the user had cancelled it.
    fn cancel(&self);
}

/// Lets the user mark a region of the live screen.
pub trait RegionPicker: Send + Sync {
    /// Returns when the user is done. `None` means cancelled.
    fn pick(&self) -> Result<Option<Rect>, ScreenError>;

    /// Ends a `pick` that waits in another thread, as if the user had cancelled it.
    fn cancel(&self);
}

/// Reads the same region again and again, for a video.
pub trait RegionCapture: Send + Sync {
    /// Call it on the thread that will read the pictures: the grabber cannot move to another one.
    fn open(&self, region: Rect) -> Result<Box<dyn RegionGrabber>, ScreenError>;
}

pub trait RegionGrabber {
    /// Fills `rgb` with one picture in the layout of [`RgbImage`]. The mouse pointer is not in it.
    fn grab(&mut self, rgb: &mut [u8]) -> Result<(), ScreenError>;
}

/// Marks the region that is being recorded.
pub trait RegionBorder: Send + Sync {
    /// The border is visible until the returned value is dropped.
    fn show(&self, region: Rect) -> Result<Box<dyn VisibleBorder>, ScreenError>;
}

pub trait VisibleBorder: Send {}

/// Opens pictures in editor windows. Several can be open at the same time.
pub trait PictureEditor: Send + Sync {
    /// Gets an editor ready that nobody sees yet. Call it before the picture exists, so that the user does not
    /// have to wait afterwards. Returns at once, and [`PreparedEditor::open`] tells what has gone wrong.
    fn prepare(&self) -> Box<dyn PreparedEditor>;

    /// Closes all editors without saving, and those that are only prepared as soon as they are opened. Their
    /// sessions end as discarded, only one that has already begun to save may finish that. Returns at once, the
    /// sessions end a moment later.
    fn close_all(&self);
}

/// An editor that waits for its picture. It ends when this is dropped.
pub trait PreparedEditor {
    /// Returns as soon as the picture is on its way to the editor.
    fn open(self: Box<Self>, picture: Arc<RgbImage>) -> Result<Box<dyn EditorSession>, ScreenError>;
}

pub trait EditorSession: Send {
    /// Returns when the user has saved or closed the picture.
    ///
    /// An error means that the editor has failed. The caller still has the picture that it opened, and
    /// saves it without notes, so that nothing is lost.
    fn wait(self: Box<Self>) -> Result<EditorOutcome, ScreenError>;
}

/// The name of a screenshot in a folder of its own. `annotations.json` says it too.
pub const SCREENSHOT_FILE: &str = "screenshot.png";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorOutcome {
    Discarded,
    /// The clean picture and the text of `annotations.json`.
    Project {
        image: RgbImage,
        annotations: Vec<u8>,
    },
    /// One finished picture per note.
    Pictures {
        notes: Vec<NotePicture>,
        delivery: Delivery,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePicture {
    pub image: RgbImage,
    pub note_name: Option<String>,
}

/// What goes to the clipboard after the pictures have been saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Files,
    PathOfFirst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenCommand {
    /// Starts a recording, or ends the one that is running.
    ToggleVideo,
    TakeScreenshot,
    /// Takes a screenshot and opens it in the editor.
    EditScreenshot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenActivity {
    /// The user is marking a region. The picker has the keyboard.
    pub picking: bool,
    pub recording: bool,
    pub exporting: bool,
    pub open_editors: usize,
}

/// What happens to a recording that is running or being saved when the program ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportsAtExit {
    Finish,
    Abandon,
}

pub trait ScreenControl: Send + Sync {
    /// Returns at once.
    fn send(&self, command: ScreenCommand);

    fn activity(&self) -> ScreenActivity;

    /// Closes pickers and editors and deals with recordings. A second call with `Abandon` ends a first
    /// one that still waits for an export.
    fn stop(&self, exports: ExportsAtExit);
}
