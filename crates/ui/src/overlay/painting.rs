//! Draws windows into memory.

use std::{io, ptr};

use tool_os::windows::MemoryBitmap;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DC_BRUSH, DC_PEN, FillRect, GetStockObject, IntersectClipRect, Polygon, RestoreDC, SaveDC, SelectObject,
    SetBkMode, SetDCBrushColor, SetDCPenColor, SetTextAlign, SetTextColor, SetViewportOrgEx, TA_BASELINE,
    TRANSPARENT, TextOutW,
};

use super::fonts::{Fonts, utf16};
use super::layout::{Label, MeterArea, Size, WindowLayout};
use super::level_meter::{LevelMeter, Point};
use crate::color::Color;

/// Draws everything except the level meter.
pub fn draw_window(layout: &WindowLayout, fonts: &Fonts) -> io::Result<MemoryBitmap> {
    let Size { width, height } = layout.size;
    let frame = layout.frame_width;
    // A negative size becomes a huge one here, which is refused.
    let picture = MemoryBitmap::new(width as u32, height as u32)?;
    fill(&picture, RECT { left: 0, top: 0, right: width, bottom: height }, layout.palette.border);
    let inside = RECT { left: frame, top: frame, right: width - frame, bottom: height - frame };
    fill(&picture, inside, layout.palette.background);
    for label in &layout.labels {
        draw_label(&picture, label, fonts);
    }
    Ok(picture)
}

/// Draws the level meter over the former one. A window without a place for it stays as it is.
pub fn draw_meter(picture: &MemoryBitmap, layout: &WindowLayout, meter: &LevelMeter) {
    let Some(MeterArea { left, top, size }) = layout.meter else { return };
    let to_pixels = |point: &Point| POINT { x: pixel(point.x), y: pixel(point.y) };
    let points: Vec<_> = meter.curve(size).iter().map(to_pixels).collect();
    let area = RECT { left: 0, top: 0, right: size.width, bottom: size.height };
    let color = layout.palette.border.for_gdi();
    let context = picture.context();
    // SAFETY: the context belongs to `picture`, and `RestoreDC` gives it back unchanged. The system
    // always has the two objects. Pointer and length describe `points`.
    unsafe {
        let unchanged = SaveDC(context);
        SetViewportOrgEx(context, left, top, ptr::null_mut());
        IntersectClipRect(context, area.left, area.top, area.right, area.bottom);
        fill(picture, area, layout.palette.background);
        SelectObject(context, GetStockObject(DC_PEN));
        SelectObject(context, GetStockObject(DC_BRUSH));
        SetDCPenColor(context, color);
        SetDCBrushColor(context, color);
        Polygon(context, points.as_ptr(), points.len() as i32);
        RestoreDC(context, unchanged);
    }
}

fn draw_label(picture: &MemoryBitmap, label: &Label, fonts: &Fonts) {
    fonts.with_font(picture, label.role, |context| {
        for line in &label.lines {
            let text = utf16(&line.text);
            // SAFETY: the context belongs to `picture`, and pointer and length describe `text`.
            unsafe {
                SetBkMode(context, TRANSPARENT as i32);
                SetTextAlign(context, TA_BASELINE);
                SetTextColor(context, label.color.for_gdi());
                TextOutW(context, line.left, line.baseline, text.as_ptr(), text.len() as i32);
            }
        }
    });
}

fn fill(picture: &MemoryBitmap, area: RECT, color: Color) {
    let context = picture.context();
    // SAFETY: the context belongs to `picture`, and the system always has this brush.
    unsafe {
        SetDCBrushColor(context, color.for_gdi());
        FillRect(context, &area, GetStockObject(DC_BRUSH));
    }
}

/// Rounds half up.
fn pixel(position: f64) -> i32 {
    (position + 0.5) as i32
}
