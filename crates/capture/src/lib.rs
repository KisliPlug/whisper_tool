//! Frozen screen, region picker, region capture and recording border on Windows.
//!
//! The process has to be aware of the scaling of each monitor (per monitor, version 2). Only then do
//! mouse positions, windows and captured pixels use the same coordinates.
#![cfg(windows)]

mod cancellation;
mod canvas;
mod desktop;
pub mod geometry;
mod hint;
mod picker_window;
pub mod pixels;
mod region_border;
mod region_capture;
mod region_picker;
mod screenshot_source;
pub mod selection;

use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::screen::{RegionBorder, RegionCapture, RegionPicker, ScreenshotSource};

/// Freezes the screen and lets the user mark a region of the picture, on all monitors.
pub fn screenshot_source(log: Arc<dyn ActivityLog>) -> Box<dyn ScreenshotSource> {
    Box::new(screenshot_source::FrozenScreen::new(log))
}

/// Lets the user mark a region while the screen goes on changing, on all monitors.
pub fn region_picker() -> Box<dyn RegionPicker> {
    Box::new(region_picker::LiveScreen::default())
}

pub fn region_capture() -> Box<dyn RegionCapture> {
    Box::new(region_capture::ScreenCapture)
}

pub fn region_border() -> Box<dyn RegionBorder> {
    Box::new(region_border::RedBorder)
}
