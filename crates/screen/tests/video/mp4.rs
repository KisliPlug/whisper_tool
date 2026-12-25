use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::Case;
use tool_screen::video::mp4::{ffmpeg_arguments, write_frames};

use crate::video::support::{bytes, cases, frame_rate, gray, index, list, size, spooled};

#[test]
fn ffmpeg_gets_the_recorded_command() {
    for Case { index, input, output } in cases("mp4_command") {
        let target = Path::new("<path>");
        let arguments = ffmpeg_arguments(size(&input), frame_rate(&input["fps"]), target);
        let arguments: Vec<_> = arguments.iter().map(|argument| argument.to_string_lossy()).collect();
        assert_eq!(json!(arguments), json!(list(&output["argv"])[1..]), "case {index}");
    }
}

fn sent_to_ffmpeg(size: (u32, u32), frames: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut sent = Vec::new();
    write_frames(&mut spooled(size, frames), &mut sent, &StopSwitch::new()).expect("enough memory");
    sent
}

#[test]
fn ffmpeg_gets_the_recorded_frames() {
    let mut compared = 0;
    for Case { index: case, input, output } in cases("mp4_command") {
        let Value::Array(frames) = &input["frames_rgb_b64"] else {
            continue;
        };
        let sent = sent_to_ffmpeg(size(&input), frames.iter().map(bytes));
        assert_eq!(sent, bytes(&output["stdin_b64"]), "case {case}");
        let checksum: String = Sha256::digest(&sent).iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(checksum, output["stdin_sha256"], "case {case}");
        compared += 1;
    }
    assert_eq!(compared, 6);
}

/// The other cases have large frames, of which only the size was recorded.
#[test]
fn the_length_of_the_input_fits_to_the_announced_size() {
    for Case { index: case, input, output } in cases("mp4_command") {
        let count = index(&input["frame_count"]);
        let sent = sent_to_ffmpeg(size(&input), vec![gray(size(&input), 7); count]);
        assert_eq!(sent.len(), index(&output["stdin_bytes"]), "case {case}");
    }
}
