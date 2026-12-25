//! What the program prints.

use std::io::{self, IsTerminal, Write};
use std::sync::Arc;

use tool_core::audio_input::InputDevice;
use tool_core::clock::WallClock;
use tool_core::config::Settings;
use tool_core::device_reference::DeviceReference;
use tool_core::speech::Device;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    White,
    Red,
    Green,
    Yellow,
    Magenta,
    Cyan,
}

/// Short lines for somebody who looks at the console or at its log file.
pub trait StatusLines: Send + Sync {
    fn print(&self, color: Color, text: &str);
}

/// Prints status lines on the standard output.
pub struct Console {
    clock: Arc<dyn WallClock>,
    colored: bool,
}

impl Console {
    pub fn new(clock: Arc<dyn WallClock>, colored: bool) -> Self {
        Self { clock, colored }
    }

    fn line(&self, color: Color, text: &str) -> String {
        let time = format!("[{}]", self.clock.now().time_of_day());
        format!("  {} {text}\n", painted(&time, color, self.colored))
    }
}

impl StatusLines for Console {
    fn print(&self, color: Color, text: &str) {
        // The console may have been closed. The program goes on without it.
        let _ = io::stdout().write_all(self.line(color, text).as_bytes());
    }
}

/// Whether the standard output is a terminal that shows colors. On Windows this call is what makes it show them.
pub fn enable_colors() -> bool {
    io::stdout().is_terminal() && interpret_color_codes()
}

#[cfg(windows)]
fn interpret_color_codes() -> bool {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, SetConsoleMode,
    };

    let console = io::stdout().as_raw_handle();
    let mut mode = 0;
    // SAFETY: the standard output stays open, and `mode` outlives the call that writes to it.
    unsafe {
        GetConsoleMode(console, &mut mode) != 0
            && SetConsoleMode(console, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
fn interpret_color_codes() -> bool {
    true
}

/// What the banner shows.
pub struct BannerFacts<'a> {
    pub settings: &'a Settings,
    /// Where the recognition really runs.
    pub device: Device,
    /// Label of the microphone that is really used.
    pub microphone: &'a str,
}

/// The overview that is printed when the program is ready.
pub fn banner(facts: &BannerFacts<'_>, colored: bool) -> String {
    let paint = |text: &str, color| painted(text, color, colored);
    let ruler = |character: &str| format!("  {}\n", paint(&character.repeat(60), Color::Cyan));
    let mut rows = general_rows(facts);
    rows.extend(key_rows(facts.settings));
    let rows: String = rows
        .iter()
        .map(|row| format!("    {:<15}: {}{}\n", row.label, paint(&row.value, row.color), row.remark))
        .collect();
    format!(
        "\n{edge}  {title}\n{separator}{rows}{separator}    Press {keys} to exit.\n{edge}\n",
        edge = ruler("═"),
        separator = ruler("─"),
        title = paint("  Whisper Voice Input + Screen Capture", Color::Cyan),
        keys = paint("Ctrl+C", Color::Red),
    )
}

/// One line of the banner.
struct Row {
    label: &'static str,
    value: String,
    color: Color,
    remark: String,
}

impl Row {
    fn fact(label: &'static str, value: impl Into<String>) -> Self {
        Self { label, value: value.into(), color: Color::Yellow, remark: String::new() }
    }

    fn key(label: &'static str, hotkey: &str, how_to_use: &str) -> Self {
        Self { label, value: hotkey.to_uppercase(), color: Color::Green, remark: format!(" ({how_to_use})") }
    }
}

fn general_rows(facts: &BannerFacts<'_>) -> Vec<Row> {
    let settings = facts.settings;
    let mut rows = vec![
        Row::fact("Model", &settings.model_size),
        Row::fact("Language", settings.language.as_deref().unwrap_or("auto")),
    ];
    if settings.language.is_none() && !settings.allowed_languages.is_empty() {
        rows.push(Row::fact("Allowed langs", settings.allowed_languages.join(", ")));
    }
    let sample_rate = settings.input_sample_rate.map_or_else(|| "auto".to_owned(), |rate| rate.to_string());
    let device = match facts.device {
        Device::Cuda => "✓ CUDA",
        Device::Cpu => "CPU",
    };
    rows.push(Row {
        remark: format!(" (capture sr: {sample_rate})"),
        ..Row::fact("Microphone", facts.microphone)
    });
    rows.push(Row::fact("Device", device));
    rows
}

fn key_rows(settings: &Settings) -> Vec<Row> {
    let mut rows = vec![
        Row::key("Voice hotkey", &settings.hotkey, "hold to record"),
        Row::key("Command hotkey", &settings.command_hotkey, "hold, speak a command, release"),
        Row::key("Focus-lock", &settings.focus_lock_hotkey, "tap to block focus-steal, tap again to release"),
    ];
    if settings.focus_lock_auto_enable {
        rows.push(Row {
            color: Color::Green,
            remark: " on startup".to_owned(),
            ..Row::fact("Focus-lock auto", "enabled")
        });
    }
    let screen = &settings.screen;
    if screen.enabled {
        rows.extend([
            Row::key("Video hotkey", &screen.video_hotkey, "tap to toggle"),
            Row::key("Shot hotkey", &screen.screenshot_hotkey, "tap — plain"),
            Row::key("Shot+edit", &screen.screenshot_edit_hotkey, "tap, draw, save in annotator"),
            Row::fact("Output dir", screen.output_dir.display().to_string()),
        ]);
    } else {
        rows.push(Row::fact("Screen capture", "disabled"));
    }
    rows
}

const DEVICE_HINTS: &str = "
Set config.yaml input_device to an index above, a device name substring, or null.
A missing or busy device is not fatal: the app falls back to the system
default and then to any working microphone. On Windows the tray menu
changes it at runtime.
Use input_sample_rate: auto unless a device needs a fixed capture rate.
";

/// The answer to `--list-input-devices`. `>` marks what `config.yaml` means, `*` what the system uses.
pub fn device_table(devices: &[InputDevice], configured: &DeviceReference) -> String {
    let mut table = "Available microphone input devices:\n".to_owned();
    if devices.is_empty() {
        table.push_str("  No microphones found.\n");
        return table;
    }
    table.push_str("  idx  default  channels  default_sr  host api        name\n");
    table.extend(devices.iter().map(|device| device_row(device, configured)));
    table.push_str(DEVICE_HINTS);
    table
}

fn device_row(device: &InputDevice, configured: &DeviceReference) -> String {
    let marker = if device.matches(configured) {
        '>'
    } else if device.is_default {
        '*'
    } else {
        ' '
    };
    format!(
        "{marker} {:>3}  {:>7}  {:>8}  {:>10}  {:<14}  {name}\n",
        device.index,
        if device.is_default { "yes" } else { "no " },
        device.channels,
        device.default_sample_rate.trunc(),
        device.host_api.chars().take(14).collect::<String>(),
        name = device.name.trim(),
    )
}

/// Puts the text between the codes that switch the color on and off.
fn painted(text: &str, color: Color, colored: bool) -> String {
    let code = match color {
        Color::Red => 31,
        Color::Green => 32,
        Color::Yellow => 33,
        Color::Magenta => 35,
        Color::Cyan => 36,
        Color::White => 37,
    };
    if colored { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_owned() }
}

#[cfg(test)]
mod tests {
    use tool_core::clock::LocalTime;

    use super::*;

    /// 12:34:56, as in the recorded lines.
    struct FixedClock;

    impl WallClock for FixedClock {
        fn now(&self) -> LocalTime {
            LocalTime { year: 2026, month: 1, day: 2, hour: 12, minute: 34, second: 56, microsecond: 0 }
        }
    }

    #[test]
    fn recorded_status_lines_look_the_same() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "print_status") {
            let color = match case.input["color"].as_str() {
                None => Color::White,
                Some("\x1b[31m") => Color::Red,
                Some("\x1b[36m") => Color::Cyan,
                Some(other) => panic!("case {}: unexpected color {other:?}", case.index),
            };
            let text = case.input["message"].as_str().unwrap();
            let line = |colored| Console::new(Arc::new(FixedClock), colored).line(color, text);
            assert_eq!(line(true), case.output["ansi"], "case {}", case.index);
            if !text.contains('\x1b') {
                assert_eq!(line(false), case.output["plain"], "case {}", case.index);
            }
        }
    }
}
