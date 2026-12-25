//! Replays whole sessions that were recorded with the former editor, and compares the state after every step.

use std::fmt::Write as _;

use eframe::egui::{Key, Modifiers};
use serde_json::{Map, Value, json};
use tool_annotator::document::Note;
use tool_annotator::editor::{FONT_SIZES, Focus, GRID_SIZES, Picking, STROKE_WIDTHS, Scale};
use tool_annotator::geometry::Area;
use tool_annotator::item::{Item, ItemId, NoteId, Shape};
use tool_annotator::shortcuts::{Action, KeyPress, action};
use tool_annotator::wheel::{RingButton, Section};
use tool_annotator::workspace::{Command, Workspace};

use crate::recorded::{cases, color, draft, items, list, number, point, text, tool, tool_name, whole};

/// Parts of the recording that only describe the former page. The button that cancels belongs to the window.
const NOT_COMPARED: [&str; 4] = ["focus", "scroll", "drag", "cancels"];
/// The former editor could also be closed with files. Nothing uses them any more.
const NOT_REPLAYED: &str = "signals";

#[test]
fn sessions_run_as_recorded() {
    let mut corrections = Corrections::load();
    let mut differences = String::new();
    for case in cases("editor_sessions").iter().filter(|case| case.input["name"] != NOT_REPLAYED) {
        let name = text(&case.input["name"]);
        let mut session = Session::default();
        // Of a long session only the last steps were recorded.
        let is_complete = case.output["first_stored_step"] == 0;
        let mut expected = if is_complete { object(&case.input["initial"]) } else { Map::new() };
        for (number, step) in list(&case.output["steps"]).iter().enumerate() {
            session.perform(step);
            if let Some(changed) = step.get("changed") {
                expected.extend(object(changed));
            }
            corrections.apply(name, number, &mut expected);
            for difference in session.differences_to(&expected) {
                writeln!(differences, "{name} step {number} {}: {difference}", step["op"])
                    .expect("a string takes everything");
            }
        }
    }
    assert!(differences.is_empty(), "\n{differences}");
    corrections.assert_all_used();
}

/// What this editor does differently on purpose: other values after some steps, and the reason for each session.
struct Corrections(Map<String, Value>);

impl Corrections {
    fn load() -> Self {
        Self(object(&tool_fixtures::document(env!("CARGO_MANIFEST_DIR"), "editor_sessions_changed")))
    }

    fn apply(&mut self, session: &str, step: usize, expected: &mut Map<String, Value>) {
        let Some(correction) = self.0.get_mut(session) else { return };
        let steps = correction["steps"].as_object_mut().expect("steps with values");
        let Some(values) = steps.remove(&step.to_string()) else { return };
        for (key, value) in object(&values) {
            let is_recorded = expected.get(&key).is_some_and(|recorded| {
                in_words_of_the_state(&key, recorded) == in_words_of_the_state(&key, &value)
            });
            let reason = &correction["reason"];
            assert!(!is_recorded, "{session} step {step}: {key} is as it was recorded, but: {reason}");
            expected.insert(key, value);
        }
    }

    fn assert_all_used(&self) {
        for (session, correction) in &self.0 {
            assert_eq!(correction["steps"], json!({}), "{session} has no such steps");
        }
    }
}

#[derive(Default)]
struct Session {
    workspace: Workspace,
    saves: usize,
    /// What the text field brings back with `Ctrl+Z`.
    before_typing: String,
}

impl Session {
    fn perform(&mut self, step: &Value) {
        let editor = &mut self.workspace.editor;
        match text(&step["op"]) {
            "key" => self.press_key(step),
            "down" if step.get("button").is_none() => self.press(step),
            "move" => editor.drag_to(point(step)),
            "up" if step.get("button").is_none() => editor.release(),
            // On the picture, the other buttons only end typing.
            "down" => editor.leave_field(),
            "up" => {}
            "type" => self.type_text(text(&step["text"])),
            "rename_set" => editor.type_note_name(text(&step["text"])),
            "rename_open" => editor.edit_note_name(),
            "focus_note_text" => editor.edit_note_text(),
            "focus_text_item" => {
                let item = editor.document().active_items().filter(|item| item.is_text()).nth(index(step));
                let item = item.expect("the text item exists").id;
                editor.edit_text(item);
            }
            "new_note" => editor.add_note(),
            "select_note" => {
                let note = editor.document().notes()[index(step)].id;
                editor.show_note(note);
            }
            _ => self.click(step),
        }
    }

    fn press_key(&mut self, step: &Value) {
        let held = |name: &str| step.get(name).is_some_and(|held| *held == true);
        let modifiers =
            Modifiers { ctrl: held("ctrl"), command: held("ctrl"), shift: held("shift"), ..Modifiers::NONE };
        let key = key(text(&step["code"]));
        let press = KeyPress { key, place: Some(key), modifiers, repeated: false };
        match action(press, self.workspace.editor.focus()) {
            Some(Action::Run(command)) => self.workspace.run(command),
            Some(Action::Save(_)) => self.saves += 1,
            Some(Action::Text(_) | Action::Move(_) | Action::Nothing) => {}
            None if self.workspace.editor.focus() == Focus::Picture => {}
            None => self.press_in_field(key, modifiers.ctrl),
        }
    }

    /// Text fields know these keys by themselves.
    fn press_in_field(&mut self, key: Key, ctrl: bool) {
        let name = key.name();
        if ctrl && key == Key::Z {
            self.set_field_text(&self.before_typing.clone());
        } else if !ctrl && name.len() == 1 {
            self.type_text(&name.to_lowercase());
        }
    }

    /// Text fields lie above the picture and take the press.
    fn press(&mut self, step: &Value) {
        let position = point(step);
        let editor = &mut self.workspace.editor;
        let is_field = |item: &&Item| item.is_text() && item.area().contains(position, 0.0);
        let field = editor.document().active_items().rev().find(is_field).map(|item| item.id);
        if let Some(field) = field {
            editor.edit_text(field);
            return;
        }
        let toggle = step.get("shift").is_some_and(|shift| *shift == true);
        editor.press(position, if toggle { Picking::Toggle } else { Picking::Replace });
    }

    fn type_text(&mut self, typed: &str) {
        self.before_typing = self.field_text();
        self.set_field_text(&(self.before_typing.clone() + typed));
    }

    fn field_text(&self) -> String {
        let document = self.workspace.editor.document();
        match self.workspace.editor.focus() {
            Focus::Picture => panic!("no text field has the focus"),
            Focus::NoteText => document.active_note().text.clone(),
            Focus::NoteName => {
                let note = document.active_note();
                note.name.clone().unwrap_or_else(|| note.display_name())
            }
            Focus::Text(id) => {
                let item = document.item(id).expect("the text item exists");
                let Shape::Text(field) = &item.shape else { panic!("only texts have a field") };
                field.text.clone()
            }
        }
    }

    fn set_field_text(&mut self, text: &str) {
        let editor = &mut self.workspace.editor;
        match editor.focus() {
            Focus::Picture => panic!("no text field has the focus"),
            Focus::NoteText => editor.type_note_text(text),
            Focus::NoteName => editor.type_note_name(text),
            Focus::Text(id) => editor.type_text(id, text),
        }
    }

    /// On something outside of the picture and of the text fields.
    fn click(&mut self, step: &Value) {
        let Workspace { editor, wheel, zoom } = &mut self.workspace;
        editor.leave_field();
        match text(&step["op"]) {
            "tool_pill" | "wheel_dot" => self.workspace.run(Command::ToggleWheel),
            "wheel_section" => wheel.choose_section(section(text(&step["section"]))),
            "wheel_drag" => wheel.drag_to(point(&step["to"]), window()),
            "ctrl_wheel" => *zoom = zoom.turned(-number(&step["delta"]).signum()),
            "snap_toggle" => editor.toggle_snapping(),
            "settings_clear" => editor.clear_note(),
            "pick_color" => editor.choose_color(color(&step["color"])),
            "pick_tool" => self.workspace.press_ring(ring_button(text(&step["tool"]))),
            "slider_step" | "slider_set" => self.move_slider(step),
            "button" if step["name"] == "cancel" => {}
            "button" => self.saves += 1,
            other => panic!("unknown step: {other}"),
        }
    }

    fn move_slider(&mut self, step: &Value) {
        let editor = &mut self.workspace.editor;
        let stepped = |scale: Scale, value: u32| match step.get("direction") {
            Some(direction) if number(direction) > 0.0 => scale.above(value),
            Some(_) => scale.below(value),
            None => whole(&step["value"]),
        };
        editor.keep_adjusting();
        match text(&step["slider"]) {
            "stroke" => editor.set_stroke_width(stepped(STROKE_WIDTHS, editor.stroke_width())),
            "text" => editor.set_font_size(stepped(FONT_SIZES, editor.font_size())),
            "grid" => editor.set_grid_size(stepped(GRID_SIZES, editor.grid().size)),
            other => panic!("unknown slider: {other}"),
        }
        editor.finish_adjusting();
    }

    fn differences_to(&self, expected: &Map<String, Value>) -> Vec<String> {
        let actual = self.state();
        let compared = expected.iter().filter(|(key, _)| !NOT_COMPARED.contains(&key.as_str()));
        compared
            .filter_map(|(key, expected)| {
                let (expected, actual) = (in_words_of_the_state(key, expected), &actual[key]);
                (expected != *actual)
                    .then(|| format!("{key}\n    recorded {expected}\n    now      {actual}"))
            })
            .collect()
    }

    /// The same parts as in the recording. Items are written as this program prints them.
    fn state(&self) -> Value {
        let Workspace { editor, wheel, zoom } = &self.workspace;
        let anchor = printed(wheel.anchor(window()));
        let wheel = wheel
            .section()
            .map(|section| json!([section_name(section), button_name(wheel.highlighted()), anchor]));
        json!({
            "tool": tool_name(editor.tool()),
            "color": editor.style().color.name(),
            "width": editor.style().width,
            "font_size": editor.style().font_size,
            "snap": editor.grid().snapping,
            "grid_size": editor.grid().size,
            "zoom": zoom.factor(),
            "active_note": editor.document().active_note().id.0,
            "notes": editor.document().notes().iter().map(note_value).collect::<Vec<_>>(),
            "items": editor.document().items.iter().map(printed).collect::<Vec<_>>(),
            "selected": editor.selection().iter().map(|id| format!("item{}", id.0)).collect::<Vec<_>>(),
            "draft": editor.draft().map(printed_draft),
            "copied_items": editor.copied_items().len(),
            "undo_depth": editor.history().undo_steps(),
            "redo_depth": editor.history().redo_steps(),
            "wheel": wheel,
            "wheel_anchor": anchor,
            "renaming": editor.focus() == Focus::NoteName,
            "saves": self.saves,
        })
    }
}

fn in_words_of_the_state(key: &str, recorded: &Value) -> Value {
    match (key, recorded) {
        (_, Value::Null) => Value::Null,
        ("items", _) => items(recorded).iter().map(printed).collect(),
        ("draft", _) => draft(recorded).preview(ItemId(0), NoteId(0)).map(printed_draft).into(),
        ("zoom", _) => json!(number(recorded)),
        ("wheel", _) => json!([recorded["mode"], recorded["hover"], printed(point(recorded))]),
        ("wheel_anchor", _) => json!(printed(point(recorded))),
        _ => recorded.clone(),
    }
}

fn printed(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
}

/// Drafts have no number and no note yet.
fn printed_draft(draft: Item) -> String {
    printed(Item { id: ItemId(0), note: NoteId(0), ..draft })
}

fn note_value(note: &Note) -> Value {
    let mut value = json!({"id": note.id.0, "text": note.text});
    if let Some(name) = &note.name {
        value["name"] = json!(name);
    }
    value
}

/// The page of the recording was that large.
fn window() -> Area {
    Area::new(0.0, 0.0, 1084.0, 721.0)
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().expect("an object").clone()
}

fn index(step: &Value) -> usize {
    whole(&step["index"]) as usize
}

fn section(name: &str) -> Section {
    [Section::Tools, Section::Colors, Section::Settings]
        .into_iter()
        .find(|section| section_name(*section) == name)
        .unwrap_or_else(|| panic!("no such section: {name}"))
}

fn section_name(section: Section) -> &'static str {
    match section {
        Section::Tools => "tools",
        Section::Colors => "colors",
        Section::Settings => "settings",
    }
}

fn ring_button(name: &str) -> RingButton {
    tool(name).map_or(RingButton::Clear, RingButton::Tool)
}

fn button_name(button: RingButton) -> &'static str {
    match button {
        RingButton::Tool(tool) => tool_name(tool),
        RingButton::Clear => "clear",
    }
}

/// `KeyS` is the place of the letter on the keyboard, as pages name it.
fn key(code: &str) -> Key {
    let name = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")).unwrap_or(code);
    let key = match name {
        "Equal" => Some(Key::Equals),
        _ => Key::ALL.iter().copied().find(|key| key.name() == name),
    };
    key.unwrap_or_else(|| panic!("unknown key: {code}"))
}
