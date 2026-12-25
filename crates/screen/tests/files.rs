//! Replays recorded names of files, and pictures.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use tool_core::clock::{LocalTime, WallClock};
use tool_core::png_format::{self, Compression};
use tool_core::screen::RgbImage;
use tool_fixtures::{Case, load};
use tool_screen::naming::{batch_stems, slug};
use tool_screen::store::{Store, write_new_file};

/// 2026-03-04 05:06:07.089012, the time of all recorded names.
const TIME: LocalTime =
    LocalTime { year: 2026, month: 3, day: 4, hour: 5, minute: 6, second: 7, microsecond: 89_012 };

struct StoppedClock;

impl WallClock for StoppedClock {
    fn now(&self) -> LocalTime {
        TIME
    }
}

fn cases(name: &str) -> Vec<Case> {
    load(env!("CARGO_MANIFEST_DIR"), name)
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn number(value: &Value) -> u32 {
    value.as_u64().and_then(|number| u32::try_from(number).ok()).expect("a number")
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

#[test]
fn names_of_notes_become_parts_of_file_names() {
    for Case { index, input, output } in cases("slugify") {
        assert_eq!(slug(input.as_str().unwrap_or_default()), output, "case {index}");
    }
}

fn stays(code: u32) -> bool {
    let Some(character) = char::from_u32(code) else {
        return false;
    };
    let name = format!("a{character}a");
    slug(&name) == name
}

/// The recorded table is older than the one of the program. That one may know more letters, but it must
/// not have lost any.
#[test]
fn letters_and_digits_of_all_languages_stay() {
    for Case { output, .. } in cases("word_char_ranges") {
        let ranges: Vec<_> = list(&output["inclusive_ranges"])
            .iter()
            .map(|range| number(&range[0])..=number(&range[1]))
            .collect();
        let count: usize = ranges.iter().map(|range| range.clone().count()).sum();
        assert_eq!(count, number(&output["count"]) as usize);
        for code in ranges.iter().cloned().flatten() {
            assert!(stays(code), "U+{code:04X}");
        }
        for code in 0..0x100 {
            let expected = code == u32::from('-') || ranges.iter().any(|range| range.contains(&code));
            assert_eq!(stays(code), expected, "U+{code:04X}");
        }
    }
}

#[test]
fn pictures_that_are_saved_together_have_different_names() {
    for Case { index, input, output } in cases("png_series_stems") {
        let names: Vec<_> = list(&input["note_names"]).iter().map(Value::as_str).collect();
        assert_eq!(json!(batch_stems(&names)), output["stems"], "case {index}");
    }
}

/// The endings that are taken. `"full"` means all numbers that the program tries.
fn taken_endings(value: &Value) -> Vec<String> {
    if value == "full" {
        return (1..=999)
            .map(|number| if number == 1 { String::new() } else { format!("_{number}") })
            .collect();
    }
    list(value).iter().map(|ending| text(ending).to_owned()).collect()
}

fn create_new_name(folder: &Path, input: &Value) -> io::Result<String> {
    let store = Store::new(folder, Arc::new(StoppedClock));
    let path = if input["kind"] == "dir" {
        store.create_folder(text(&input["prefix"]), TIME)?
    } else {
        store.create_png(text(&input["stem"]), TIME, |path| write_new_file(path, |_| Ok(())))?
    };
    Ok(path.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

#[test]
fn a_taken_name_gets_a_number() {
    for Case { index, input, output } in cases("unique_paths") {
        assert_eq!(text(&input["stamp"]), TIME.file_stamp());
        assert_eq!(number(&input["microsecond"]), TIME.microsecond);
        let folder = tempfile::tempdir().unwrap();
        for ending in taken_endings(&input["existing_suffixes"]) {
            let stamp = format!("{}{ending}", TIME.file_stamp());
            if input["kind"] == "dir" {
                fs::create_dir(folder.path().join(format!("{}{stamp}", text(&input["prefix"])))).unwrap();
            } else {
                fs::write(folder.path().join(format!("{}_{stamp}.png", text(&input["stem"]))), "old")
                    .unwrap();
            }
        }
        assert_eq!(create_new_name(folder.path(), &input).unwrap(), text(&output), "case {index}");
        assert!(folder.path().join(text(&output)).exists());
    }
}

/// Name and content of all chunks.
fn chunks(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const CHECKSUM: usize = 4;
    let mut rest = file.strip_prefix(SIGNATURE).expect("a PNG file");
    let mut chunks = Vec::new();
    while let Some((length, after)) = rest.split_first_chunk() {
        let length = u32::from_be_bytes(*length) as usize;
        let (name, after) = after.split_at(4);
        chunks.push((String::from_utf8_lossy(name).into_owned(), after[..length].to_vec()));
        rest = &after[length + CHECKSUM..];
    }
    chunks
}

/// The names of all chunks. Large pictures have many `IDAT` in a row, which counts as one.
fn chunk_names(file: &[u8]) -> Vec<String> {
    let mut names: Vec<_> = chunks(file).into_iter().map(|(name, _)| name).collect();
    names.dedup();
    names
}

fn header(file: &[u8]) -> Value {
    let (_, header) = chunks(file).swap_remove(0);
    let side =
        |start: usize| header[start..start + 4].iter().fold(0, |side, &byte| (side << 8) | u32::from(byte));
    json!({
        "width": side(0),
        "height": side(4),
        "bit_depth": header[8],
        "color_type": header[9],
        "compression": header[10],
        "filter": header[11],
        "interlace": header[12],
    })
}

fn decoded(file: &[u8]) -> RgbImage {
    let mut reader = png::Decoder::new(io::Cursor::new(file)).read_info().expect("a header");
    let mut pixels = vec![0; reader.output_buffer_size().expect("a small picture")];
    let frame = reader.next_frame(&mut pixels).expect("a picture");
    RgbImage { width: frame.width, height: frame.height, pixels }
}

#[test]
fn pictures_are_compressed() {
    let row = |y: u32| (0..300).flat_map(move |x: u32| [x as u8, y as u8, (x + y) as u8]);
    let picture = RgbImage { width: 300, height: 200, pixels: (0..200).flat_map(row).collect() };
    for compression in [Compression::Fast, Compression::default()] {
        let mut file = Vec::new();
        png_format::write(&picture, compression, &mut file).unwrap();
        assert!(file.len() < picture.pixels.len() / 2, "{} bytes", file.len());
    }
}

#[test]
fn pictures_are_written_without_loss_and_without_metadata() {
    for Case { index, input, output } in cases("png_writer") {
        let picture = RgbImage {
            width: number(&input["width"]),
            height: number(&input["height"]),
            pixels: BASE64_STANDARD.decode(text(&input["rgb_b64"])).unwrap(),
        };
        let recorded = BASE64_STANDARD.decode(text(&output["png_b64"])).unwrap();
        assert_eq!(decoded(&recorded), picture, "case {index}");
        for compression in [Compression::Fast, Compression::default()] {
            let mut file = Vec::new();
            png_format::write(&picture, compression, &mut file).unwrap();
            assert_eq!(header(&file), output["ihdr"], "case {index}");
            assert_eq!(chunk_names(&file), chunk_names(&recorded), "case {index}");
            assert_eq!(decoded(&file), picture, "case {index}");
        }
    }
}
