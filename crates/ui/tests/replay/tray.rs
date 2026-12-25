//! The icon, its texts and its menu.

use std::path::Path;

use serde_json::Value;
use tool_core::tray::{TrayCommand, TrayStatus};
use tool_fixtures::Case;
use tool_ui::TrayPaths;
use tool_ui::color::Color;
use tool_ui::tray::dot_icon::{Circle, dot_pixels};
use tool_ui::tray::menu::{MenuAction, main_menu};
use tool_ui::tray::status::{dot_color, menu_text, tooltip};
use tool_ui::tray::viewer::{Place, Target, find_target};

use crate::replay::support::{ItemLook, item_look, list, load, recorded_item_look, replay, text};

/// The color of the recorded icon with this name.
fn icon_color(name: &Value) -> Color {
    let icon = load("tray_icons").into_iter().find(|icon| icon.input["name"] == *name).unwrap();
    let channels = list(&icon.input["rgb"]).iter().map(|channel| channel.as_u64().unwrap() as u32);
    Color(channels.fold(0, |color, channel| (color << 8) | channel))
}

const OTHER_TEXT: &str = "a failure does not always concern the budget for restarts";
const NOTHING_TO_ADOPT: &str = "there is no other process to adopt";
const NO_ICON: &str = "the icon belongs to the running program and disappears with it";
const CHANGED_STATES: &[(usize, &str)] = &[
    (0, OTHER_TEXT),
    (1, OTHER_TEXT),
    (2, OTHER_TEXT),
    (3, OTHER_TEXT),
    (4, OTHER_TEXT),
    (5, OTHER_TEXT),
    (6, OTHER_TEXT),
    (7, OTHER_TEXT),
    (9, NOTHING_TO_ADOPT),
    (13, NOTHING_TO_ADOPT),
    (14, NO_ICON),
    (15, NO_ICON),
];

#[test]
fn the_status_has_the_recorded_texts_and_colors() {
    replay("tray_state", CHANGED_STATES, |Case { index, input, output }| {
        let status = match text(&input["process"]) {
            "running" => TrayStatus::Running { process_id: 4242 },
            _ => TrayStatus::Stopping,
        };
        assert_eq!(tooltip(status), text(&output["tooltip"]), "case {index}");
        assert_eq!(menu_text(status), text(&output["status_item"]), "case {index}");
        assert_eq!(dot_color(status), icon_color(&output["icon"]), "case {index}");
    });
}

#[test]
fn a_failure_keeps_its_color_but_names_no_reason() {
    let recorded = load("tray_state").into_iter().filter(|case| case.input["failed"] == true);
    for Case { output, .. } in recorded {
        assert_eq!(dot_color(TrayStatus::Failed), icon_color(&output["icon"]));
    }
    assert_eq!(tooltip(TrayStatus::Failed), "Whisper: failed");
    assert_eq!(menu_text(TrayStatus::Failed), "Status: Whisper: failed");
}

fn action_of(handler: &str) -> MenuAction {
    let folder = |path: &str| MenuAction::Open(Place::Folder(path.into()));
    let log = |path: &str| MenuAction::Open(Place::Log(path.into()));
    match handler {
        "Start-Process explorer.exe $script:LogDir" => folder("logs"),
        "Open-PathOrParent (Resolve-ConfiguredOutputDir)" => folder("output"),
        "Open-Log (Get-ActivityLogPath)" => log("activity.log"),
        "Open-Log $script:OutLog" => log("whisper.log"),
        "Open-Log $script:ErrLog" => log("whisper.err.log"),
        "Open-Log $script:TrayLog" => log("whisper-tray.log"),
        "Invoke-Restart" => MenuAction::Send(TrayCommand::Restart),
        "Invoke-Stop" => MenuAction::Send(TrayCommand::Stop),
        other => panic!("unknown handler {other}"),
    }
}

#[test]
fn the_menu_has_the_recorded_items() {
    let paths = TrayPaths {
        logs_folder: "logs".into(),
        output_folder: "output".into(),
        activity_log: "activity.log".into(),
        stdout_log: "whisper.log".into(),
        stderr_log: "whisper.err.log".into(),
        tray_log: "whisper-tray.log".into(),
    };
    let menu = main_menu(TrayStatus::Starting, &paths);
    let recorded = &load("tray_menu")[0].output["menu"];
    let looks: Vec<ItemLook> = menu.iter().map(item_look).collect();
    assert_eq!(looks, list(recorded).iter().map(recorded_item_look).collect::<Vec<_>>());
    for (entry, recorded) in menu.iter().zip(list(recorded)) {
        let recorded = recorded["on_click"].as_str().map(action_of);
        assert_eq!(entry.action(), recorded.as_ref(), "{entry:?}");
    }
}

#[test]
fn logs_and_folders_open_as_recorded() {
    for Case { index, input, output } in load("tray_open_log") {
        let situation = text(&input["path"]);
        let path = if situation == "existing folder" { "<folder>" } else { r"<folder>\exists.log" };
        let place = match text(&input["function"]) {
            "Open-Log" => Place::Log(path.into()),
            "Open-PathOrParent" => Place::Folder(path.into()),
            other => panic!("unknown function {other}"),
        };
        let exists = |path: &Path| match situation {
            "nothing exists" => false,
            "missing file, folder exists" => path == Path::new("<folder>"),
            _ => true,
        };
        let recorded = list(&output["start_process"]).first().map(|process| {
            match (text(&process["file"]), text(&process["args"])) {
                ("notepad.exe", file) => Target::Notepad(file.into()),
                ("explorer.exe", folder) => Target::Explorer(folder.into()),
                (path, _) => Target::Explorer(path.into()),
            }
        });
        assert_eq!(find_target(&place, &exists), recorded, "case {index}");
    }
}

/// The recorded dot lies half a pixel further right and lower, and its rim is smoothed in another way.
#[test]
fn the_dot_has_the_recorded_shape_and_size() {
    const RECORDED: Circle = Circle { center: 8.5, radius: 6.0 };
    const SIDE: usize = 16;
    let own_area: u32 = dot_pixels(SIDE, Color(0)).chunks(4).map(|pixel| u32::from(pixel[3])).sum();
    for Case { index, output, .. } in load("tray_icons") {
        let rows = list(&output["argb_rows"]).iter().flat_map(|row| text(row).split(' '));
        let opacity: Vec<_> = rows.map(|pixel| u8::from_str_radix(&pixel[..2], 16).unwrap()).collect();
        for (position, opacity) in opacity.iter().enumerate() {
            let (column, row) = (position % SIDE, position / SIDE);
            let difference = opacity.abs_diff(RECORDED.coverage(column, row));
            assert!(difference <= 80, "case {index}: {difference} in column {column}, row {row}");
        }
        let area: u32 = opacity.iter().copied().map(u32::from).sum();
        assert!(own_area.abs_diff(area) < 5 * 255, "case {index}: {own_area} instead of {area}");
    }
}
