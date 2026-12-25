use serde_json::{Value, json};
use tool_core::screen::RgbImage;
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::Case;
use tool_screen::video::grid::{cell_size, frame_indices, label_corner, label_size, label_text, render_grid};
use tool_screen::video::labels::LabelFont;
use tool_screen::video::lanczos::resize;

use crate::video::support::{bytes, cases, frame_rate, index, list, number, size, spooled};

#[test]
fn shown_frames_are_spread_evenly() {
    for Case { index: case, input, output } in cases("grid_frame_indices") {
        assert_eq!(json!(frame_indices(index(&input["frame_count"]))), output, "case {case}");
    }
}

const VISIBLE_ROW: &str = "a flat region gets cells with a height of 1 pixel instead of no picture at all";
const CHANGED_LAYOUTS: &[(usize, &str)] = &[(16, VISIBLE_ROW), (84, VISIBLE_ROW), (86, VISIBLE_ROW)];

#[test]
fn cells_and_labels_are_where_they_were() {
    for Case { index: case, input, output } in cases("grid_layout") {
        let cell = cell_size(number(&input["width"]), number(&input["height"]));
        let shown = frame_indices(index(&input["frame_count"]));
        assert_eq!(json!(shown), output["frame_indices"], "case {case}");
        if let Some((_, reason)) = CHANGED_LAYOUTS.iter().find(|(changed, _)| *changed == case) {
            assert_eq!(output["cell"], json!([cell.0, 0]), "case {case}: {reason}");
            assert_eq!(cell.1, 1, "case {case}: {reason}");
            continue;
        }
        let rate = frame_rate(&input["fps"]);
        let label = |(position, &frame): (usize, &usize)| {
            let (left, top) = label_corner(position, cell);
            json!({ "at": [left, top], "text": label_text(position, shown.len(), frame, rate) })
        };
        let labels: Vec<_> = shown.iter().enumerate().map(label).collect();
        assert_eq!(json!([cell.0, cell.1]), output["cell"], "case {case}");
        assert_eq!(json!([cell.0 * 4, cell.1 * 3]), output["canvas"], "case {case}");
        assert_eq!(label_size(cell.1), output["font_px"], "case {case}");
        assert_eq!(json!(labels), output["labels"], "case {case}");
    }
}

#[test]
fn cells_have_the_recorded_sizes() {
    let [widths, sizes] = <[Case; 2]>::try_from(cases("grid_cell_size")).ok().unwrap();
    let height = number(&widths.input["height"]);
    let odd: Vec<_> = (number(&widths.input["width_from"])..=number(&widths.input["width_to"]))
        .map(|width| (width, cell_size(width, height).0))
        .filter(|&(_, cell)| cell != 600)
        .collect();
    assert_eq!(json!(odd), widths.output["width_cell_when_not_600"]);

    for row in list(&sizes.output["rows_width_height_cellwidth_cellheight"]) {
        let recorded = (number(&row[2]), number(&row[3]).max(1));
        assert_eq!(cell_size(number(&row[0]), number(&row[1])), recorded, "{row}");
    }
}

#[test]
fn labels_have_the_recorded_texts() {
    for Case { index: case, input, output } in cases("grid_labels") {
        let shown = frame_indices(index(&input["frame_count"]));
        let rate = frame_rate(&input["fps"]);
        let texts: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(position, &frame)| label_text(position, shown.len(), frame, rate))
            .collect();
        assert_eq!(json!(texts), output, "case {case}");
    }
}

/// The recorded labels were written with Arial, which every Windows has.
#[cfg(windows)]
#[test]
fn letters_are_placed_as_recorded() {
    let font = tool_screen::video::labels::label_font();
    for Case { index: case, input, output } in cases("grid_label_metrics") {
        let pixels_per_em = number(&input["font_px"]);
        let measured = json!({
            "ascent": font.ascent(pixels_per_em) as u32,
            "descent": font.descent(pixels_per_em) as u32,
            "advance": font.advance(input["text"].as_str().unwrap(), pixels_per_em) as u32,
        });
        let recorded = json!({
            "ascent": output["ascent"],
            "descent": output["descent"],
            "advance": output["advance"].as_f64().unwrap() as u32,
        });
        assert_eq!(measured, recorded, "case {case}");
    }
}

#[test]
fn a_file_that_is_no_font_is_refused() {
    assert!(LabelFont::new(b"no font").is_none());
}

#[test]
fn smaller_pictures_have_the_recorded_pixels() {
    for Case { index: case, input, output } in cases("lanczos_resize") {
        let (width, height) = size(&input);
        let picture = RgbImage { width, height, pixels: bytes(&input["rgb_b64"]) };
        let (new_width, new_height) = (number(&input["new_width"]), number(&input["new_height"]));
        let resized = resize(picture, new_width, new_height);
        assert_eq!((resized.width, resized.height), (new_width, new_height));
        assert_eq!(resized.pixels, bytes(&output["rgb_b64"]), "case {case}");
    }
}

/// The pictures of the recorded grids. Red moves from frame to frame.
fn gradient((width, height): (u32, u32), shift: u32) -> Vec<u8> {
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    pixels.flat_map(|(x, y)| [x * 9 + shift, y * 13, (x + y) * 5]).map(|value| value as u8).collect()
}

fn pixel(picture: &RgbImage, x: u32, y: u32) -> Value {
    let start = ((y * picture.width + x) * 3) as usize;
    json!(picture.pixels[start..start + 3])
}

#[test]
fn grids_show_the_recorded_frames() {
    for (Case { index: case, input, output }, step) in cases("grid_rendered").into_iter().zip([60, 7]) {
        let count = number(&input["frame_count"]);
        let frames = (0..count).map(|number| gradient(size(&input), number * step));
        let rate = frame_rate(&input["fps"]);
        let grid = render_grid(&mut spooled(size(&input), frames), rate, &StopSwitch::new()).unwrap();
        assert_eq!(json!([grid.width, grid.height]), output["canvas"], "case {case}");
        for probe in list(&output["probe_pixels_bottom_right_of_each_cell"]) {
            let shown = pixel(&grid, number(&probe["x"]), number(&probe["y"]));
            assert_eq!(shown, probe["rgb"], "case {case}: {probe}");
        }
    }
}

#[test]
fn every_shown_frame_has_a_label() {
    let size = (200, 60);
    let frames = (0..5).map(|_| vec![128; 200 * 60 * 3]);
    let rate = frame_rate(&json!(15));
    let grid = render_grid(&mut spooled(size, frames), rate, &StopSwitch::new()).unwrap();
    for position in 0..12 {
        let (left, top) = label_corner(position, size);
        let mut pixels = (top..top + 16).flat_map(|y| (left..left + 60).map(move |x| (x, y)));
        // The frames are gray and the unused cells are black.
        let has_letters = pixels.any(|(x, y)| number(&pixel(&grid, x, y)[0]) >= 250);
        assert_eq!(has_letters, position < 5, "cell {position}");
    }
}
