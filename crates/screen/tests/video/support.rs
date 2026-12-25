//! What all tests of recordings use.

use std::io::Cursor;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::Value;
use tool_core::screen::Rect;
use tool_fixtures::Case;
use tool_screen::video::Recording;
use tool_screen::video::pacing::FrameRate;
use tool_screen::video::spool::{SpoolWriter, SpooledFrames};

pub(crate) fn cases(name: &str) -> Vec<Case> {
    tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), name)
}

pub(crate) fn number(value: &Value) -> u32 {
    value.as_u64().and_then(|number| u32::try_from(number).ok()).expect("a small number")
}

pub(crate) fn index(value: &Value) -> usize {
    number(value) as usize
}

pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

/// The keys `width` and `height`.
pub(crate) fn size(value: &Value) -> (u32, u32) {
    (number(&value["width"]), number(&value["height"]))
}

pub(crate) fn frame_rate(value: &Value) -> FrameRate {
    value.as_f64().and_then(FrameRate::new).expect("a frame rate")
}

pub(crate) fn bytes(value: &Value) -> Vec<u8> {
    BASE64_STANDARD.decode(value.as_str().expect("a text")).expect("Base64")
}

/// Stores frames as a recording does.
pub(crate) fn spooled(
    (width, height): (u32, u32),
    frames: impl IntoIterator<Item = Vec<u8>>,
) -> SpooledFrames {
    let mut writer =
        SpoolWriter::new(width, height, Box::new(Cursor::new(Vec::new()))).expect("a compressor");
    for frame in frames {
        writer.append(frame).expect("enough memory");
    }
    writer.finish().expect("a decompressor")
}

pub(crate) fn recording(size: (u32, u32), frames: impl IntoIterator<Item = Vec<u8>>) -> Recording {
    Recording {
        region: Rect { x: 0, y: 0, width: size.0, height: size.1 },
        rate: FrameRate::DEFAULT,
        frames: spooled(size, frames),
        ended_early: None,
    }
}

/// A frame in one shade of gray.
pub(crate) fn gray((width, height): (u32, u32), value: u8) -> Vec<u8> {
    vec![value; (width * height * 3) as usize]
}

/// Pixels without any pattern. Nearly all of them have different colors.
pub(crate) fn noise((width, height): (u32, u32), seed: u32) -> Vec<u8> {
    tool_fixtures::noise(seed, (width * height * 3) as usize)
}
