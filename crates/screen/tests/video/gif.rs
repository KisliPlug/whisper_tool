use std::io::{Cursor, ErrorKind};

use gif::{ColorOutput, DecodeOptions, DisposalMethod, Frame, Repeat};
use serde_json::{Value, json};
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::Case;
use tool_screen::video::gif::{frame_milliseconds, write_gif};
use tool_screen::video::pacing::FrameRate;
use tool_screen::video::spool::SpooledFrames;

use crate::video::support::{bytes, cases, frame_rate, gray, index, list, noise, size, spooled};

const SMALL: (u32, u32) = (8, 6);

struct DecodedFrame {
    layout: Value,
    pixels: Vec<u8>,
}

struct DecodedGif {
    size: (u32, u32),
    repeat: Repeat,
    has_common_palette: bool,
    frames: Vec<DecodedFrame>,
}

impl DecodedGif {
    /// Hundredths of a second that each frame is shown.
    fn delays(&self) -> Vec<u64> {
        self.frames.iter().filter_map(|frame| frame.layout["delay_cs"].as_u64()).collect()
    }
}

/// How a frame is stored, with the keys of the recorded cases.
fn layout(frame: &Frame<'_>) -> Value {
    json!({
        "left": frame.left,
        "top": frame.top,
        "width": frame.width,
        "height": frame.height,
        "interlaced": frame.interlaced,
        "has_own_palette": frame.palette.is_some(),
        "delay_cs": frame.delay,
        "disposal": if frame.dispose == DisposalMethod::Background { 2 } else { 0 },
        "transparent_index": frame.transparent,
    })
}

fn decode(file: &[u8]) -> DecodedGif {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    let mut decoder = options.read_info(Cursor::new(file)).expect("a GIF");
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().expect("a frame") {
        let (pixels, _) = frame.buffer.as_chunks::<4>();
        let pixels = pixels.iter().flat_map(|&[red, green, blue, _]| [red, green, blue]).collect();
        frames.push(DecodedFrame { layout: layout(frame), pixels });
    }
    DecodedGif {
        size: (decoder.width().into(), decoder.height().into()),
        repeat: decoder.repeat(),
        has_common_palette: decoder.global_palette().is_some(),
        frames,
    }
}

fn encoded(frames: &mut SpooledFrames, rate: FrameRate) -> Vec<u8> {
    let mut file = Vec::new();
    write_gif(frames, rate, &mut file, &StopSwitch::new()).expect("a GIF");
    file
}

#[test]
fn frames_are_shown_for_the_recorded_time() {
    for Case { index, input, output } in cases("gif_delay") {
        let rate = frame_rate(&input["fps"]);
        assert_eq!(frame_milliseconds(rate), output["duration_ms"], "case {index}");
        for (count, delay) in [(1, "delay_cs"), (3, "delay_cs_after_three_equal_frames")] {
            let mut frames = spooled(SMALL, vec![gray(SMALL, 9); count]);
            let gif = decode(&encoded(&mut frames, rate));
            assert_eq!(json!(gif.delays()), json!([output[delay]]), "case {index}");
        }
    }
}

/// The frames of a case. Those of the large cases are described in its name.
fn recorded_frames(case: usize, input: &Value) -> Vec<Vec<u8>> {
    match (case, &input["frames_rgb_b64"]) {
        (_, Value::Array(frames)) => frames.iter().map(bytes).collect(),
        (9, _) => vec![noise(size(input), 1), noise(size(input), 2)],
        (10, _) => vec![gray(size(input), 7), gray(size(input), 200)],
        _ => panic!("case {case} has no frames"),
    }
}

/// The recorded layout without the length of the palette, which every encoder rounds up differently.
fn recorded_layout(frame: &Value) -> Value {
    let mut layout = frame.clone();
    let fields = layout.as_object_mut().expect("an object");
    let entries = fields.remove("local_table_entries");
    fields.insert("has_own_palette".to_owned(), json!(entries != Some(json!(0))));
    // Only single pictures were interlaced. It makes the file larger, and nobody loads it slowly enough to
    // see a difference.
    fields.insert("interlaced".to_owned(), json!(false));
    layout
}

#[test]
fn files_have_the_recorded_structure() {
    for Case { index: case, input, output } in cases("gif_structure") {
        let mut original = recorded_frames(case, &input);
        assert_eq!(original.len(), index(&input["frame_count"]));
        let file = encoded(&mut spooled(size(&input), original.clone()), frame_rate(&input["fps"]));
        assert_eq!(file[..6], *b"GIF89a");
        let gif = decode(&file);
        assert_eq!(gif.size, size(&output), "case {case}");
        assert_eq!((gif.repeat, gif.has_common_palette), (Repeat::Infinite, true), "case {case}");
        let layouts: Vec<_> = gif.frames.iter().map(|frame| &frame.layout).collect();
        let recorded: Vec<_> = list(&output["frames"]).iter().map(recorded_layout).collect();
        assert_eq!(json!(layouts), json!(recorded), "case {case}");
        original.dedup();
        let is_exact = gif.frames.iter().map(|frame| &frame.pixels).eq(&original);
        assert_eq!(is_exact, output["decoded_frames_are_exact"], "case {case}");
    }
}

/// The delay has 16 bits. One picture for 11 minutes does not fit in it.
#[test]
fn a_picture_that_is_shown_for_minutes_is_repeated() {
    for (count, delays) in [(9_781, vec![65_532]), (9_782, vec![65_535, 4]), (30_000, vec![65_535; 3])] {
        let mut frames = spooled(SMALL, vec![gray(SMALL, 9); count]);
        let gif = decode(&encoded(&mut frames, FrameRate::DEFAULT));
        let total = count as u64 * 67 / 10;
        assert_eq!(gif.delays()[..delays.len()], delays, "{count} frames");
        assert_eq!(gif.delays().iter().sum::<u64>(), total, "{count} frames");
        assert!(gif.frames.iter().all(|frame| frame.pixels == gray(SMALL, 9)));
    }
}

#[test]
fn too_many_colors_become_similar_ones() {
    let size = (64, 48);
    let original = noise(size, 1);
    let gif = decode(&encoded(&mut spooled(size, [original.clone()]), FrameRate::DEFAULT));
    let shown = &gif.frames[0].pixels;
    let error: u64 = original.iter().zip(shown).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
    let mean = error as f64 / original.len() as f64;
    // Noise is the worst that can happen. Each of 256 colors stands for a cube with sides of 40.
    assert!(mean < 15.0, "mean error {mean}");
}

#[test]
fn a_stopped_export_ends_at_the_next_frame() {
    let stop = StopSwitch::new();
    stop.stop();
    let mut frames = spooled(SMALL, [gray(SMALL, 1), gray(SMALL, 2)]);
    let error = write_gif(&mut frames, FrameRate::DEFAULT, Vec::new(), &stop).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
}

#[test]
fn a_picture_that_the_format_cannot_hold_is_refused() {
    let size = (u32::from(u16::MAX) + 1, 1);
    let mut frames = spooled(size, [gray(size, 1)]);
    let error = write_gif(&mut frames, FrameRate::DEFAULT, Vec::new(), &StopSwitch::new()).unwrap_err();
    assert_eq!(error.to_string(), "too large for a GIF");
}
