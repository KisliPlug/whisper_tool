//! Compares windows with reference pictures.

use std::fs::File;
use std::io::BufReader;
use std::ops::Range;
use std::path::Path;

use png::{BitDepth, ColorType, Decoder};
use serde_json::Value;
use tool_fixtures::{Case, document};
use tool_ui::overlay::fonts::Fonts;
use tool_ui::overlay::layout::{Label, WindowLayout};
use tool_ui::overlay::level_meter::LevelMeter;
use tool_ui::overlay::painting::{draw_meter, draw_window};

use crate::replay::support::{layout_of, list, load, number, text, whole_number};

/// Red, green and blue.
type Pixel = [u8; 3];

struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<Pixel>,
}

impl Picture {
    fn read(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference");
        let file = File::open(folder.join(name)).unwrap();
        let mut reader = Decoder::new(BufReader::new(file)).read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut bytes).unwrap();
        assert_eq!((frame.color_type, frame.bit_depth), (ColorType::Rgb, BitDepth::Eight));
        let pixels = bytes.chunks(3).map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
        Self { width: frame.width as i32, height: frame.height as i32, pixels }
    }

    fn draw(layout: &WindowLayout, fonts: &Fonts, meter: &LevelMeter) -> Self {
        let picture = draw_window(layout, fonts).unwrap();
        draw_meter(&picture, layout, meter);
        let pixels = picture.pixels().chunks(4).map(|pixel| [pixel[2], pixel[1], pixel[0]]).collect();
        Self { width: picture.width() as i32, height: picture.height() as i32, pixels }
    }

    fn pixel(&self, column: i32, row: i32) -> Pixel {
        self.pixels[(row * self.width + column) as usize]
    }
}

/// Column and row of every pixel.
fn positions(columns: Range<i32>, rows: Range<i32>) -> impl Iterator<Item = (i32, i32)> {
    rows.flat_map(move |row| columns.clone().map(move |column| (column, row)))
}

fn columns(label: &Label) -> Range<i32> {
    label.left..label.left + label.width
}

fn rows(label: &Label) -> Range<i32> {
    label.top..label.top + label.height
}

/// How well a label fits when the drawn picture is moved by some pixels. Zero is best.
fn difference(label: &Label, drawn: &Picture, reference: &Picture, shift: (i32, i32)) -> u32 {
    let differences = positions(columns(label), rows(label)).flat_map(|(column, row)| {
        let drawn = drawn.pixel(column + shift.0, row + shift.1);
        let reference = reference.pixel(column, row);
        [0, 1, 2].map(|channel| u32::from(drawn[channel].abs_diff(reference[channel])))
    });
    differences.sum()
}

/// Everybody chooses how Windows smooths the edges of letters, so the pixels may differ. But a text that
/// has moved, or another text, fits better at another place.
fn assert_text_is_in_place(label: &Label, drawn: &Picture, reference: &Picture) {
    let in_place = difference(label, drawn, reference, (0, 0));
    for shift in positions(-1..2, -1..2).filter(|shift| *shift != (0, 0)) {
        let moved = difference(label, drawn, reference, shift);
        assert!(in_place < moved, "{:?} fits better after a shift by {shift:?}", label.lines);
    }
}

/// The meter after a recorded series of levels.
fn recorded_meter(name: &str) -> LevelMeter {
    let recorded = document(env!("CARGO_MANIFEST_DIR"), "level_meter_sequences");
    let case = list(&recorded["cases"]).iter().find(|case| case["name"] == name).unwrap();
    let mut meter = LevelMeter::default();
    for level in list(&case["input"]["levels"]) {
        meter.push(number(level));
    }
    meter
}

fn assert_looks_like(reference: &str, input: &Value) {
    let fonts = Fonts::new(whole_number(&input["dpi"])).unwrap();
    let layout = layout_of(input, &fonts);
    let has_device = input["device_label"].as_str().is_some_and(|label| !label.is_empty());
    let meter = recorded_meter(if has_device { "speech envelope" } else { "silence" });
    let drawn = Picture::draw(&layout, &fonts, &meter);
    let expected = Picture::read(reference);
    assert_eq!((drawn.width, drawn.height), (expected.width, expected.height), "{reference}");

    let is_text = |column: i32, row: i32| {
        layout.labels.iter().any(|label| columns(label).contains(&column) && rows(label).contains(&row))
    };
    let first_wrong_pixel = positions(0..drawn.width, 0..drawn.height).find(|&(column, row)| {
        drawn.pixel(column, row) != expected.pixel(column, row) && !is_text(column, row)
    });
    assert_eq!(first_wrong_pixel, None, "{reference}");

    // A single letter is too little to tell where it belongs.
    for label in layout.labels.iter().filter(|label| label.lines[0].text.len() > 3) {
        assert_text_is_in_place(label, &drawn, &expected);
    }
}

#[test]
fn windows_look_like_the_reference_pictures() {
    const WINDOWS_PER_RESOLUTION: usize = 12;
    for Case { index, input, .. } in load("tk_layout") {
        let resolution = whole_number(&input["dpi"]);
        if resolution == 96 || resolution == 144 {
            let (window, number) = (text(&input["window"]), index % WINDOWS_PER_RESOLUTION);
            assert_looks_like(&format!("{window}_{number:02}_{resolution}dpi.png"), &input);
        }
    }
}
