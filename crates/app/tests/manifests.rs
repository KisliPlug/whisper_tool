//! No test is lost: `autotests = false` lets Cargo build only the test programs that a manifest names, so a
//! file that none of them contains would never run.
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// All Rust files below a folder. Without the folder there are none.
fn rust_files(folder: &Path) -> BTreeSet<PathBuf> {
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(folder).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.append(&mut rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.insert(path);
        }
    }
    files
}

/// `<name>.rs` or `<name>/<file in a folder>`.
fn file_of(folder: &Path, name: &str, file_in_folder: &str) -> PathBuf {
    let file = folder.join(format!("{name}.rs"));
    if file.exists() { file } else { folder.join(name).join(file_in_folder) }
}

/// The first files of the test programs that the manifest names.
fn named_programs(package: &Path, manifest: &str) -> Vec<PathBuf> {
    let tables = manifest.split("\n[").filter_map(|table| table.strip_prefix("[test]]\n"));
    let text = |table: &str, key: &str| {
        let value = table.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(" = "));
        value.map(|value| value.trim_matches('"').to_owned())
    };
    let program = |table| match text(table, "path") {
        Some(path) => package.join(path),
        None => file_of(&package.join("tests"), &text(table, "name").unwrap(), "main.rs"),
    };
    tables.map(program).collect()
}

/// The programs that Cargo finds by itself.
fn found_programs(tests: &Path) -> Vec<PathBuf> {
    let is_program = |path: &PathBuf| {
        let folder = path.parent().unwrap();
        folder == tests || (path.ends_with("main.rs") && folder.parent() == Some(tests))
    };
    rust_files(tests).into_iter().filter(is_program).collect()
}

/// Adds the file and all its modules.
fn follow(file: &Path, folder_of_modules: &Path, reached: &mut BTreeSet<PathBuf>) {
    reached.insert(file.to_owned());
    let text = fs::read_to_string(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    for line in text.lines() {
        let declared = line.trim().trim_start_matches("pub(crate) ").strip_prefix("mod ");
        if let Some(name) = declared.and_then(|rest| rest.strip_suffix(';')) {
            follow(&file_of(folder_of_modules, name, "mod.rs"), &folder_of_modules.join(name), reached);
        }
    }
}

fn files_without_a_program(package: &Path) -> Vec<PathBuf> {
    let manifest = fs::read_to_string(package.join("Cargo.toml")).unwrap().replace('\r', "");
    let tests = package.join("tests");
    let mut programs = named_programs(package, &manifest);
    if !manifest.contains("\nautotests = false\n") {
        programs.append(&mut found_programs(&tests));
    }
    let mut reached = BTreeSet::new();
    for program in programs {
        follow(&program, program.parent().unwrap(), &mut reached);
    }
    rust_files(&tests).difference(&reached).cloned().collect()
}

#[test]
fn every_test_file_belongs_to_a_program() {
    let packages = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut count = 0;
    for entry in fs::read_dir(packages).unwrap() {
        let package = entry.unwrap().path();
        if package.join("Cargo.toml").exists() {
            count += 1;
            let lost = files_without_a_program(&package);
            assert!(lost.is_empty(), "no program contains {lost:?}");
        }
    }
    assert!(count >= 15, "only {count} packages");
}

#[test]
fn a_file_that_nobody_names_is_noticed() {
    let package = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = package.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("tests/main.rs", "mod known;\n");
    write("tests/known/mod.rs", "mod part;\n");
    write("tests/known/part.rs", "");
    write("tests/known/lost.rs", "");
    write("tests/alone.rs", "");
    let programs = "[[test]]\nname = \"all\"\npath = \"tests/main.rs\"\n";
    write("Cargo.toml", &format!("[package]\nautotests = false\n\n{programs}"));
    let lost = ["tests/alone.rs", "tests/known/lost.rs"].map(|path| package.path().join(path));
    let found: BTreeSet<_> = files_without_a_program(package.path()).into_iter().collect();
    assert_eq!(found, lost.into());

    write("Cargo.toml", &format!("[package]\nautotests = false\n\n{programs}\n[[test]]\nname = \"alone\"\n"));
    assert_eq!(files_without_a_program(package.path()), [package.path().join("tests/known/lost.rs")]);
}
