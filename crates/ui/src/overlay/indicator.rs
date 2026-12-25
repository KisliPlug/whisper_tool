//! The window that shows that a recording is running and how loud the microphone is.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tool_core::input_level::InputLevel;
use tool_core::recording_mode::RecordingMode;
use tool_os::windows::{MemoryBitmap, Window, WindowHandler};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::WM_TIMER;

use super::Stage;
use super::appearance::{COMMAND, FontRole, MUTED_TEXT, VOICE};
use super::fonts::Fonts;
use super::layout::{self, Alignment, Column, MeterArea, Row, Size, TextMeasure, WindowLayout};
use super::level_meter::LevelMeter;
use super::painting::{draw_meter, draw_window};
use super::surface::{self, OverlaySpec};

/// The meter does not grow with the resolution of the screen.
const METER_SIZE: Size = Size { width: 320, height: 72 };
/// Between two columns. The speed of the wave depends on it.
const METER_STEP: Duration = Duration::from_millis(60);

pub fn layout(measure: &dyn TextMeasure, mode: RecordingMode, device_label: Option<&str>) -> WindowLayout {
    const FRAME: i32 = 2;
    const PADDING: i32 = 16;
    const GAP_BELOW_METER: i32 = 10;
    let (palette, title) = match mode {
        RecordingMode::Voice => (VOICE, "\u{25cf} Recording voice"),
        RecordingMode::Command => (COMMAND, "\u{25cf} Recording command"),
    };
    let title = Row {
        role: FontRole::IndicatorTitle,
        color: palette.title,
        text: title,
        widest_line: None,
        gap_above: 8,
        gap_below: 4,
    };
    let device = device_label.filter(|label| !label.is_empty()).map(|label| Row {
        role: FontRole::IndicatorDevice,
        color: MUTED_TEXT,
        text: label,
        widest_line: Some(METER_SIZE.width),
        gap_above: 0,
        gap_below: 6,
    });

    let rows = [Some(title), device].into_iter().flatten().collect();
    let margin = FRAME + PADDING;
    let column =
        Column { alignment: Alignment::Center, margin, smallest_width: METER_SIZE.width, top: FRAME };
    let texts = layout::stack(measure, rows, &column);
    let left = (texts.window_width - METER_SIZE.width) / 2;
    let meter = MeterArea { left, top: texts.bottom, size: METER_SIZE };
    let height = meter.top + METER_SIZE.height + GAP_BELOW_METER + FRAME;
    let size = Size { width: texts.window_width, height };
    WindowLayout { size, frame_width: FRAME, palette, labels: texts.labels, meter: Some(meter) }
}

/// In the middle of the main monitor, near its lower edge.
pub fn position(screen: Size, window: Size) -> (i32, i32) {
    const DISTANCE_BELOW: i32 = 140;
    layout::on_screen((screen.width - window.width) / 2, screen.height - window.height - DISTANCE_BELOW)
}

pub(super) fn open(
    stage: &Stage,
    mode: RecordingMode,
    device_label: Option<&str>,
    level: Arc<InputLevel>,
) -> io::Result<Window> {
    let indicator = IndicatorWindow::new(&stage.fonts, mode, device_label, level)?;
    let size = indicator.layout.size;
    let spec = OverlaySpec {
        class_name: "WhisperToolIndicator",
        position: position(stage.screen.size(), size),
        size,
        timer: METER_STEP,
    };
    surface::open(&*stage.screen, &spec, indicator)
}

struct IndicatorWindow {
    picture: MemoryBitmap,
    layout: WindowLayout,
    level: Arc<InputLevel>,
    meter: LevelMeter,
}

impl IndicatorWindow {
    fn new(
        fonts: &Fonts,
        mode: RecordingMode,
        device_label: Option<&str>,
        level: Arc<InputLevel>,
    ) -> io::Result<Self> {
        let layout = layout(fonts, mode, device_label);
        let picture = draw_window(&layout, fonts)?;
        let mut indicator = Self { picture, layout, level, meter: LevelMeter::default() };
        // Without this the wave would be missing until the first step.
        indicator.advance();
        Ok(indicator)
    }

    /// Adds the present level to the meter and draws it.
    fn advance(&mut self) {
        self.meter.push(f64::from(self.level.get()));
        draw_meter(&self.picture, &self.layout, &self.meter);
    }
}

impl WindowHandler for IndicatorWindow {
    fn handle(&mut self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        if message == WM_TIMER {
            self.advance();
            surface::redraw(window);
            return Some(0);
        }
        surface::answer(window, message, &self.picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many pixels the wave covers in the newest column of the meter.
    fn newest_column(indicator: &IndicatorWindow) -> usize {
        let MeterArea { left, top, size } = indicator.layout.meter.unwrap();
        let picture = &indicator.picture;
        let wave = indicator.layout.palette.border.blue_green_red();
        let column = (left + size.width - 1) as usize;
        let rows = picture.pixels().chunks(picture.width() as usize * 4);
        let rows = rows.skip(top as usize).take(size.height as usize);
        rows.filter(|row| row[column * 4..].starts_with(&wave)).count()
    }

    #[test]
    fn the_wave_follows_the_microphone() {
        let level = Arc::new(InputLevel::default());
        let fonts = Fonts::new(96).unwrap();
        let mut indicator =
            IndicatorWindow::new(&fonts, RecordingMode::Voice, None, Arc::clone(&level)).unwrap();
        let silent = newest_column(&indicator);
        assert!((1..=3).contains(&silent), "{silent}");

        level.set(1.0);
        indicator.advance();
        let loud = newest_column(&indicator);
        assert!(loud > 30, "{loud}");

        level.set(0.0);
        (0..30).for_each(|_| indicator.advance());
        assert_eq!(newest_column(&indicator), silent);
    }
}
