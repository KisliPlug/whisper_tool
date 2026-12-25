//! Screenshots through `slurp` and `grim`.

use std::sync::{Arc, mpsc};
use std::thread;

use serde_json::{Value, json};
use tool_core::screen::{Rect, ScreenError, Screenshot, ScreenshotSource};
use tool_core::stop_switch::StopSwitch;
use tool_fixtures::Case;
use tool_linux::SlurpAndGrim;
use tool_os::command::{CommandOutput, CommandRunner, CommandSpec};

use crate::replay::support::{
    Answer, Call, LONG, Recorder, ScriptedTools, fails, load, prints, programs, recorded_answer,
    recorded_calls, replay,
};

fn take(tools: &Arc<ScriptedTools>) -> Result<Option<Screenshot>, ScreenError> {
    SlurpAndGrim::new(tools.clone()).take()
}

/// The picture in the recorded form. `Null` means cancelled.
fn recorded_form(screenshot: Option<&Screenshot>) -> Value {
    let Some(Screenshot { image, .. }) = screenshot else { return Value::Null };
    let samples: Vec<_> = image.pixels.iter().map(|sample| format!("{sample:02x}")).collect();
    json!({"width": image.width, "height": image.height, "channels": 3, "rgb_hex": samples.concat()})
}

const CHANGED: &[(usize, &str)] = &[
    (2, "a click without dragging counts as cancelled"),
    (3, "the missing tool is named"),
    (4, "the same"),
    (10, "a reached time limit is described without the whole command"),
    (11, "the same"),
];

#[test]
fn a_marked_region_becomes_a_picture() {
    replay("grab_region", CHANGED, |Case { index, input, output }| {
        let tools = ScriptedTools::recorded(&input);
        let result = take(&tools);
        assert_eq!(tools.calls.all(), recorded_calls(&output["calls"]), "case {index}");
        let error = result.as_ref().err().map(ToString::to_string);
        assert_eq!(error.as_deref(), output["error"]["message"].as_str(), "case {index}");
        let screenshot = result.ok().flatten();
        assert_eq!(recorded_form(screenshot.as_ref()), output["returned"], "case {index}");
        if let Some(Screenshot { image, region }) = screenshot {
            let whole_picture = Rect { x: 0, y: 0, width: image.width, height: image.height };
            assert_eq!(region, whole_picture, "case {index}");
        }
    });
}

/// Tools for a user who marks this region. Every region has the picture of the first recorded case.
fn marking(region: &str) -> Arc<ScriptedTools> {
    let region = region.to_owned();
    let picture = load("grab_region")[0].input.clone();
    ScriptedTools::new(&["slurp", "grim"], move |call| match call.program() {
        "slurp" => prints(region.as_str()),
        program => recorded_answer(&picture[program]),
    })
}

#[test]
fn a_click_without_dragging_counts_as_cancelled() {
    for region in ["-1920,-10 1x1", "10,20 300x4", "10,20 4x300"] {
        let tools = marking(region);
        assert!(matches!(take(&tools), Ok(None)), "{region}");
        assert_eq!(programs(&tools.calls.all()), ["slurp"], "{region}");
    }
    // The smallest region, on a monitor to the left of the main one.
    let tools = marking("-1920,-10 5x5\n");
    assert!(matches!(take(&tools), Ok(Some(_))));
    assert_eq!(tools.calls.all()[1].command, ["grim", "-g", "-1920,-10 5x5", "-"]);
}

/// What the user is told when the tools give these answers.
fn error(installed: &[&str], answer: impl Fn(&Call) -> Answer + Send + Sync + 'static) -> String {
    let error = take(&ScriptedTools::new(installed, answer)).err();
    error.expect("no error").to_string()
}

#[test]
fn a_missing_tool_is_named() {
    assert_eq!(error(&["grim"], |_| prints("")), "slurp is not installed");
    assert_eq!(error(&["slurp"], |_| prints("")), "grim is not installed");
    assert_eq!(error(&[], |_| prints("")), "slurp and grim are not installed");
}

#[test]
fn only_a_decision_of_the_user_is_silent() {
    let no_display = error(&["slurp", "grim"], |_| fails("failed to create display\n"));
    assert_eq!(no_display, "slurp failed: exit code 1: failed to create display");
    let no_picture = error(&["slurp", "grim"], |_| prints("10,20 300x400"));
    assert!(no_picture.starts_with("grim made an unreadable picture: "), "{no_picture}");
    let cases = load("grab_region");
    for (index, program) in [(10, "slurp"), (11, "grim")] {
        let error = take(&ScriptedTools::recorded(&cases[index].input)).err().unwrap().to_string();
        assert_eq!(error, format!("{program} failed: the program did not finish in time"));
    }
}

/// A user who never marks anything. The entries tell whether the selection had been stopped before it
/// began.
#[derive(Default)]
struct Hesitating(Recorder<bool>);

impl CommandRunner for Hesitating {
    fn is_available(&self, _program: &str) -> bool {
        true
    }

    fn run(&self, _command: &CommandSpec<'_>) -> Answer {
        panic!("nobody could stop this");
    }

    fn run_until_stopped(&self, _command: &CommandSpec<'_>, stop: &StopSwitch) -> Answer {
        let (sender, stopped) = mpsc::channel();
        self.0.push(stop.is_stopped());
        stop.on_stop(move || sender.send(()).expect("somebody waits"));
        stopped.recv_timeout(LONG).expect("nobody has stopped it");
        Ok(CommandOutput::default())
    }
}

#[test]
fn a_selection_can_be_cancelled_from_outside() {
    let user = Arc::new(Hesitating::default());
    let source = SlurpAndGrim::new(user.clone());
    // Nothing is running yet, and the next selection does not count.
    source.cancel();
    for count in 1..=2 {
        thread::scope(|scope| {
            let screenshot = scope.spawn(|| source.take());
            assert_eq!(user.0.wait_for(count), vec![false; count]);
            source.cancel();
            assert!(matches!(screenshot.join().unwrap(), Ok(None)));
        });
    }
}
