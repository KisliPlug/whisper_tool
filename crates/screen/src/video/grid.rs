//! Twelve frames of a recording in one picture, for a quick look at what happens in it.

use std::io;
use std::path::Path;

use tool_core::png_format::{self, Compression};
use tool_core::screen::{RgbImage, ScreenError};
use tool_core::stop_switch::StopSwitch;
use tool_os::screen_error;

use super::Recording;
use super::export::{RecordingExporter, check_stop};
use super::labels::write_label;
use super::lanczos;
use super::pacing::FrameRate;
use super::spool::SpooledFrames;
use crate::store::write_new_file;

const COLUMNS: u32 = 4;
const ROWS: u32 = 3;
const MAX_WIDTH: u32 = 2400;

#[derive(Clone, Copy, Debug, Default)]
pub struct GridExporter;

impl RecordingExporter for GridExporter {
    fn file_name(&self) -> &'static str {
        "frames.png"
    }

    fn label(&self) -> &'static str {
        "frame grid"
    }

    fn export(&self, recording: &mut Recording, target: &Path, stop: &StopSwitch) -> Result<(), ScreenError> {
        render_grid(&mut recording.frames, recording.rate, stop)
            .and_then(|grid| {
                write_new_file(target, |output| png_format::write(&grid, Compression::default(), output))
            })
            .map_err(|error| screen_error(&error))
    }
}

/// Cells without a frame stay black.
pub fn render_grid(frames: &mut SpooledFrames, rate: FrameRate, stop: &StopSwitch) -> io::Result<RgbImage> {
    let (width, height) = (frames.width(), frames.height());
    let cell = cell_size(width, height);
    let mut grid = black_picture(cell.0 * COLUMNS, cell.1 * ROWS);
    let shown = frame_indices(frames.count());
    for (position, &index) in shown.iter().enumerate() {
        check_stop(stop)?;
        let frame = RgbImage { width, height, pixels: frames.read(index)?.to_vec() };
        paste(&mut grid, &lanczos::resize(frame, cell.0, cell.1), cell_corner(position, cell));
        let text = label_text(position, shown.len(), index, rate);
        write_label(&mut grid, &text, label_size(cell.1), label_corner(position, cell));
    }
    Ok(grid)
}

/// The first frame, the last one, and evenly spread ones between them.
pub fn frame_indices(frame_count: usize) -> Vec<usize> {
    let shown = frame_count.min((COLUMNS * ROWS) as usize);
    let steps = shown.saturating_sub(1).max(1);
    (0..shown).map(|cell| cell * (frame_count - 1) / steps).collect()
}

/// Width and height of the frames in the grid. They get smaller only when the grid would be too wide.
pub fn cell_size(width: u32, height: u32) -> (u32, u32) {
    let scale = f64::from(MAX_WIDTH) / (f64::from(width) * f64::from(COLUMNS));
    if scale >= 1.0 {
        return (width, height);
    }
    let scaled = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (scaled(width), scaled(height))
}

/// Font size in pixels per em.
pub fn label_size(cell_height: u32) -> u32 {
    const SMALLEST: u32 = 14;
    ((f64::from(cell_height) * 0.05) as u32).max(SMALLEST)
}

/// `position` is the number of the cell, counted from 0 in reading order.
pub fn label_text(position: usize, shown: usize, frame_index: usize, rate: FrameRate) -> String {
    format!("{}/{shown}  t={:.2}s", position + 1, frame_index as f64 / rate.per_second())
}

/// Left and top of a label in the grid.
pub fn label_corner(position: usize, cell: (u32, u32)) -> (u32, u32) {
    let (left, top) = cell_corner(position, cell);
    (left + 6, top + 4)
}

fn cell_corner(position: usize, (width, height): (u32, u32)) -> (u32, u32) {
    let position = position as u32;
    (position % COLUMNS * width, position / COLUMNS * height)
}

fn black_picture(width: u32, height: u32) -> RgbImage {
    RgbImage { width, height, pixels: vec![0; width as usize * height as usize * 3] }
}

fn paste(canvas: &mut RgbImage, picture: &RgbImage, (left, top): (u32, u32)) {
    let canvas_row = canvas.width as usize * 3;
    let picture_row = picture.width as usize * 3;
    let start = top as usize * canvas_row + left as usize * 3;
    let rows = canvas.pixels[start..].chunks_mut(canvas_row);
    for (target, source) in rows.zip(picture.pixels.chunks_exact(picture_row)) {
        target[..picture_row].copy_from_slice(source);
    }
}
