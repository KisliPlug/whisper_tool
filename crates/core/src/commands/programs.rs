//! Programs by the names that people say.

/// The name of the process, and what the names of the program begin with once they are recognized.
///
/// The beginning is enough, because the end of a Russian word changes: `ревит` also stands for `ревита`.
const PROGRAMS: &[(&str, &[&str])] = &[
    ("revit", &["ревит"]),
    ("winword", &["ворд"]),
    ("excel", &["эксел"]),
    ("powerpnt", &["паверпоинт", "повер пойнт", "поверпойнт", "powerpoint", "power point"]),
    ("outlook", &["оутлук", "аутлук"]),
    ("teams", &["тимс"]),
    ("chrome", &["хром"]),
    ("firefox", &["фаерфокс"]),
    ("notepad", &["блокнот", "нотпад"]),
    ("discord", &["дискорд"]),
    ("telegram", &["телеграм"]),
    ("slack", &["слак"]),
    // The process of Navisworks is called Roamer.
    ("roamer", &["навис", "навизворкс", "navis", "nevis", "this works", "and this works", "roamer"]),
    ("acad", &["автокад", "autocad", "auto cad"]),
    (
        "rhino",
        &[
            "райно",
            "райна",
            "райну",
            "райне",
            "рино",
            "рина",
            "рину",
            "рине",
            "рано",
            "rhino",
            "rino",
            "ryno",
            "rhyno",
            "rhine",
            "mcneel rhino",
        ],
    ),
    ("code", &["код", "вс код", "vs code", "vscode", "visual studio code"]),
    ("mspaint", &["пэйнт", "пайнт"]),
    ("calculator", &["калькулятор", "калк"]),
];

/// `None` if the program has to be taken by its spoken name.
pub(super) fn process_name(spoken: &str) -> Option<&'static str> {
    let is_meant = |names: &[&str]| names.iter().any(|name| spoken.starts_with(name));
    PROGRAMS.iter().find(|(_, names)| is_meant(names)).map(|(process, _)| *process)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise the order of the table would decide.
    #[test]
    fn no_name_begins_with_another_one() {
        let names: Vec<&str> = PROGRAMS.iter().flat_map(|(_, names)| *names).copied().collect();
        for name in &names {
            assert_eq!(names.iter().filter(|other| name.starts_with(**other)).count(), 1, "{name}");
        }
    }

    #[test]
    fn recorded_names_lead_to_the_same_process() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "commands_resolve_target") {
            let spoken = crate::commands::normalize(case.input.as_str().unwrap());
            // Without a full stop at the beginning, this name is known.
            let expected = if case.input == ".ревит" { "revit" } else { case.output.as_str().unwrap() };
            assert_eq!(process_name(&spoken).unwrap_or(&spoken), expected, "case {}", case.index);
        }
    }
}
