//! The size and the place of the window, and the habits of the window toolkit that do not fit to this program.

use std::sync::Arc;

use eframe::egui::style::ScrollStyle;
use eframe::egui::{Context, RawInput, SurrenderFocusOn, ThemePreference, Vec2, ViewportBuilder, vec2};
use tool_core::screen::Rect;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::window::{Theme, Window};

use super::app_icon::app_icon;
use super::fonts::FontSet;
use super::layout::{PICTURE_MARGIN, PanelLayout, SCROLL_BAR, StatusBarLayout, ToolColumnLayout};
use super::theme;

pub(super) const TITLE: &str = "Whisper Screenshot Annotator";
/// How far one notch of the mouse wheel usually scrolls.
pub(super) const POINTS_PER_NOTCH: f32 = 100.0;

/// The frame and the title that the system adds to a window.
const FRAME: Vec2 = vec2(16.0, 39.0);
/// With frame. A small screenshot does not make the window small.
const USUAL: Vec2 = vec2(1100.0, 760.0);
/// Without frame. Everything has room here.
const SMALLEST: Vec2 = vec2(964.0, 641.0);
/// What the window shows around the picture.
const AROUND_PICTURE: Vec2 = vec2(
    (ToolColumnLayout::WIDTH + PanelLayout::WIDTH + 2.0 * PICTURE_MARGIN) as f32,
    (StatusBarLayout::HEIGHT + 2.0 * PICTURE_MARGIN) as f32,
);

/// Without a place: [`place`] knows the picture.
pub(super) fn native() -> eframe::NativeOptions {
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_icon(app_icon())
        .with_inner_size(USUAL - FRAME)
        .with_min_inner_size(SMALLEST)
        .with_clamp_size_to_monitor_size(true)
        .with_always_on_top();
    eframe::NativeOptions {
        viewport,
        persist_window: false,
        // The places of the keys decide, and the window turns them into copies and pastes.
        clipboard_shortcuts: false,
        // The window shares its own ones with the saved pictures.
        system_font_fallback: false,
        ..eframe::NativeOptions::default()
    }
}

/// With frame, in points. The picture gets the room for its own size: a pixel of the screen for each of its own.
fn size_for((width, height): (u32, u32), pixels_per_point: f32) -> Vec2 {
    (vec2(width as f32, height as f32) / pixels_per_point + AROUND_PICTURE + FRAME).max(USUAL)
}

/// Puts the window into the middle of its monitor, and makes it smaller where there is less room. The window is
/// not visible before its first picture.
pub(super) fn place(window: &Window, picture: (u32, u32)) {
    let scale = window.scale_factor() as f32;
    let wanted = size_for(picture, scale);
    // Wayland does not say where a window will be, and finds a place by itself.
    let Some(monitor) = window.current_monitor() else {
        let inner = (wanted - FRAME) * scale;
        resize(window, PhysicalSize::new(inner.x as u32, inner.y as u32));
        return;
    };
    let (mut corner, size) = (monitor.position(), monitor.size());
    let free = free_part(Rect { x: corner.x, y: corner.y, width: size.width, height: size.height });
    let place = placed(((wanted.x * scale) as u32, (wanted.y * scale) as u32), free);

    let (mut inner, outer) = (window.inner_size(), window.outer_size());
    let frame = (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height));
    inner.width = place.width.saturating_sub(frame.0);
    inner.height = place.height.saturating_sub(frame.1);
    // A small monitor has no room for the usual smallest size.
    let smallest = (vec2(inner.width as f32, inner.height as f32) / scale).min(SMALLEST);
    window.set_min_inner_size(Some(LogicalSize::new(smallest.x, smallest.y)));
    resize(window, inner);
    (corner.x, corner.y) = (place.x, place.y);
    window.set_outer_position(corner);
}

/// In a window that is too small, everything gets smaller. Call it before every frame.
pub(super) fn fit_into_window(context: &Context, input: &RawInput) {
    const SMALLEST_SCALE: f32 = 0.5;
    // Computed from its own result, the scale is never quite the same.
    const TOLERANCE: f32 = 0.001;
    // A minimized window has no size.
    let Some(window) = input.screen_rect else { return };
    let size = window.size() * context.zoom_factor();
    let scale = (size / SMALLEST).min_elem().clamp(SMALLEST_SCALE, 1.0);
    if (scale - context.zoom_factor()).abs() > TOLERANCE {
        context.set_zoom_factor(scale);
    }
}

fn resize(window: &Window, inner: PhysicalSize<u32>) {
    // The answer is the new size where the system knows it at once. The window hears of it in any case.
    let _ = window.request_inner_size(inner);
}

/// The window with its frame: in the middle of the free part of a monitor, and not larger than that.
fn placed((width, height): (u32, u32), free: Rect) -> Rect {
    let (width, height) = (width.min(free.width), height.min(free.height));
    Rect {
        x: free.x + ((free.width - width) / 2) as i32,
        y: free.y + ((free.height - height) / 2) as i32,
        width,
        height,
    }
}

/// The part of a monitor that the taskbar does not cover.
#[cfg(windows)]
fn free_part(monitor: Rect) -> Rect {
    // The whole monitor will do when Windows does not say it.
    tool_os::windows::free_part_of_monitor(monitor.x, monitor.y).unwrap_or(monitor)
}

/// The system does not tell where its bars are.
#[cfg(not(windows))]
fn free_part(monitor: Rect) -> Rect {
    monitor
}

/// The title bar is as dark as the window, whatever the system prefers.
pub(super) fn color_title(window: &Window) {
    window.set_theme(Some(Theme::Dark));
    color_frame(window);
}

#[cfg(windows)]
fn color_frame(window: &Window) {
    use eframe::egui::Color32;
    use winit::platform::windows::{Color, WindowExtWindows as _};

    let color = |color: Color32| Color::from_rgb(color.r(), color.g(), color.b());
    window.set_title_background_color(Some(color(theme::PANEL)));
    window.set_title_text_color(color(theme::SOFT));
    window.set_border_color(Some(color(theme::BORDER)));
}

#[cfg(not(windows))]
fn color_frame(_window: &Window) {}

pub(super) fn apply(context: &Context, fonts: &FontSet) {
    context.set_fonts(fonts.definitions.clone());
    for provider in &fonts.fallbacks {
        context.add_font_provider(Arc::clone(provider));
    }
    context.options_mut(|options| {
        options.theme_preference = ThemePreference::Dark;
        options.zoom_with_keyboard = false;
        options.quit_shortcuts.clear();
        options.input_options.line_scroll_speed = POINTS_PER_NOTCH;
        // The editor decides when typing ends.
        options.input_options.surrender_focus_on = SurrenderFocusOn::Never;
    });
    context.all_styles_mut(|style| {
        style.spacing.scroll = scroll_bars();
        style.interaction.interact_radius = 0.0;
        // Everything is there at once.
        style.animation_time = 0.0;
        theme::apply(&mut style.visuals);
    });
}

/// They stand next to what they scroll, and never cover it.
fn scroll_bars() -> ScrollStyle {
    const GAP: f32 = 2.0;
    let mut bars = ScrollStyle::solid();
    bars.bar_inner_margin = GAP;
    bars.bar_width = SCROLL_BAR as f32 - 2.0 * GAP;
    bars.bar_outer_margin = GAP;
    bars.handle_min_length = 32.0;
    // Shadows at the edges of what is scrolled would darken the picture.
    bars.fade.strength = 0.0;
    bars
}

/// The mouse wheel scrolls as far as the user has set it for all programs.
#[cfg(windows)]
pub(super) fn follow_mouse_settings(context: &Context) {
    // The usual speed is a good one when Windows does not say it.
    if let Ok(lines) = tool_os::windows::lines_per_notch() {
        let speed = scroll_speed(lines);
        context.options_mut(|options| options.input_options.line_scroll_speed = speed);
    }
}

/// The system has no such setting.
#[cfg(not(windows))]
pub(super) fn follow_mouse_settings(_context: &Context) {}

#[cfg(windows)]
fn scroll_speed(lines_per_notch: u32) -> f32 {
    const USUAL_LINES: f32 = 3.0;
    // More stands for a whole page.
    const MOST_LINES: u32 = 20;
    POINTS_PER_NOTCH * lines_per_notch.min(MOST_LINES) as f32 / USUAL_LINES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_follows_the_picture() {
        assert_eq!(size_for((200, 100), 1.0), USUAL);
        // 364 and 72 points are next to the picture, and there is a frame.
        assert_eq!(size_for((1000, 900), 1.0), vec2(1380.0, 1011.0));
        assert_eq!(size_for((2000, 1800), 2.0), vec2(1380.0, 1011.0));
    }

    #[cfg(windows)]
    #[test]
    fn the_mouse_wheel_scrolls_as_far_as_windows_says() {
        assert_eq!(scroll_speed(3), POINTS_PER_NOTCH);
        assert_eq!(scroll_speed(6), 2.0 * POINTS_PER_NOTCH);
        assert_eq!(scroll_speed(u32::MAX), scroll_speed(20));
    }

    #[test]
    fn the_window_is_not_larger_than_the_free_part_of_its_monitor() {
        let free = Rect { x: 0, y: 0, width: 2560, height: 1528 };
        assert_eq!(placed((2700, 1650), free), free);
    }

    #[test]
    fn the_window_stands_in_the_middle_of_its_monitor() {
        let first = Rect { x: 0, y: 0, width: 1920, height: 1040 };
        assert_eq!(placed((1100, 760), first), Rect { x: 410, y: 140, width: 1100, height: 760 });
        let on_the_left = Rect { x: -1920, y: 40, width: 1920, height: 1040 };
        let expected = Rect { x: -1860, y: 40, width: 1800, height: 1040 };
        assert_eq!(placed((1800, 1100), on_the_left), expected);
    }
}
