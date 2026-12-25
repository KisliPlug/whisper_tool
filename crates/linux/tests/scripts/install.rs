//! `install.sh` on a computer that has all packages and an NVIDIA card.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::MutexGuard;

use tempfile::TempDir;
use tool_core::mutex::lock;
use tool_fixtures::load;

use crate::TURN;
use crate::scripts::{Outcome, copy_script, search_path, texts, write_program};

/// Stands for every program that the script starts. It writes down the call.
const PROGRAM: &str = r#"#!/bin/sh
echo "${0##*/} $*" >> "$CALLS"
"#;
/// What `cargo clean` does in newer versions with a folder that Cargo has not created. `$CALLS` gets its name.
const CLEANING: &str = r#"case "$*" in
  "clean "*--target-dir*) exit 101 ;;
  "clean "*) echo "in $CARGO_TARGET_DIR" >> "$CALLS" ;;
esac"#;
/// What the script copies when the build has ended.
const RESULTS: [&str; 4] = [
    "target/release/whisper-tool",
    "target/release/whisper-annotator",
    "target/engine-cpu/release/whisper-engine",
    "target/engine-cuda/release/whisper-engine",
];

struct Computer {
    _turn: MutexGuard<'static, ()>,
    folder: TempDir,
}

impl Computer {
    fn new() -> Self {
        let computer = Self { _turn: lock(&TURN), folder: tempfile::tempdir().unwrap() };
        fs::create_dir(computer.path("tools")).unwrap();
        for name in ["pacman", "sudo"] {
            computer.has(name, "");
        }
        computer.has("cargo", CLEANING);
        computer.has("nvidia-smi", "echo 8.6");
        computer.has("c++", "echo 15.2.1");
        computer.has("nvcc", "echo 'Build cuda_13.1'");
        for file in RESULTS {
            fs::create_dir_all(computer.path(file).parent().unwrap()).unwrap();
            fs::write(computer.path(file), "new").unwrap();
        }
        copy_script("install.sh", computer.folder.path());
        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// A program that goes on with `ending`.
    fn has(&self, name: &str, ending: &str) {
        write_program(&self.path("tools").join(name), &format!("{PROGRAM}{ending}"));
    }

    fn install(&self, arguments: &[String]) -> Outcome {
        let output = Command::new(self.path("install.sh"))
            .args(arguments)
            .env("PATH", search_path(&self.path("tools")))
            .env("CALLS", self.path("calls"))
            .env("HOME", self.folder.path())
            .env("CARGO_TARGET_DIR", self.path("elsewhere"))
            // The toolkit of this computer would come before the stand-in.
            .env("CUDA_PATH", self.path("no-toolkit"))
            .env_remove("NVCC_CCBIN")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        output.into()
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.path("calls")).unwrap_or_default()
    }

    fn installed(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path("bin").join(name)).ok()
    }
}

/// `--venv` named the folder for the Python packages.
const WITH_VENV: [usize; 5] = [2, 3, 4, 5, 8];

#[test]
fn the_options_are_understood_as_before() {
    for case in load(env!("CARGO_MANIFEST_DIR"), "install_sh_args") {
        let computer = Computer::new();
        let outcome = computer.install(&texts(&case.input["argv"]));
        let (code, wanted) = (&case.output["exit_code"], &case.output["settings"]);
        if WITH_VENV.contains(&case.index) {
            assert_eq!(outcome.code, 2, "case {}", case.index);
            assert_eq!(outcome.errors, "Unknown option: --venv\n", "case {}", case.index);
            continue;
        }
        assert_eq!(*code, outcome.code, "case {}: {}", case.index, outcome.errors);
        if let Some(settings) = wanted.as_str() {
            let with_cuda = computer.calls().contains("--features cuda");
            assert_eq!(settings.contains("cuda=1"), with_cuda, "case {}", case.index);
        } else {
            assert_eq!(outcome.errors.trim_end(), case.output["stderr"], "case {}", case.index);
            assert_eq!(computer.calls(), "", "case {}", case.index);
        }
    }
}

#[test]
fn the_programs_come_out_of_the_own_build_folder() {
    let computer = Computer::new();
    let outcome = computer.install(&[]);
    assert_eq!(outcome.code, 0, "{}", outcome.errors);
    for name in RESULTS {
        let name = name.replace("target/", "").replace("release/", "");
        assert_eq!(computer.installed(&name).as_deref(), Some("new"), "{name}");
    }
    let calls = computer.calls();
    let build = "cargo build --release --locked -p whisper-tool -p tool-annotator --target-dir target\n";
    assert!(calls.contains(build), "{calls}");
    assert!(!calls.contains("cargo clean"), "{calls}");
    assert!(!calls.contains("sudo"), "{calls}");
}

/// The program prefers the recognition for the card, also an old one.
#[test]
fn without_a_card_nothing_for_it_stays_installed() {
    let computer = Computer::new();
    assert_eq!(computer.install(&[]).code, 0);
    computer.has("nvidia-smi", "exit 1");
    let outcome = computer.install(&[]);
    assert_eq!(outcome.code, 0, "{}", outcome.errors);
    assert!(computer.installed("engine-cpu/whisper-engine").is_some());
    assert!(!computer.path("bin/engine-cuda").exists());
}

/// The compiler of CUDA 13 stops when it has to build for an older card.
#[test]
fn cards_that_cuda_does_not_know_are_left_out() {
    let computer = Computer::new();
    computer.has("cargo", r#"echo "cards: $CMAKE_CUDA_ARCHITECTURES" >> "$CALLS""#);
    computer.has("nvidia-smi", "printf '6.1\\n12.0\\n8.6\\n8.6\\n'");
    assert_eq!(computer.install(&[]).code, 0);
    let calls = computer.calls();
    assert!(calls.contains("--features cuda\ncards: 120-real;86-real\n"), "{calls}");
}

#[test]
fn a_card_that_cuda_does_not_know_is_like_none() {
    let computer = Computer::new();
    computer.has("nvidia-smi", "echo 6.1");
    let outcome = computer.install(&[]);
    assert_eq!(outcome.code, 0, "{}", outcome.errors);
    assert!(outcome.output.contains("Recognition will run on the processor."), "{}", outcome.output);
    let calls = computer.calls();
    assert!(!calls.contains("--features cuda"), "{calls}");
}

/// Cargo notices none of this.
#[test]
fn a_build_that_does_not_fit_any_more_is_thrown_away() {
    let computer = Computer::new();
    // Older and newer versions of Cargo have other names for the folder.
    let sources = [("cpu", "whisper-rs-sys-1"), ("cuda", "whisper-rs-sys/1")];
    let [cpu_cache, cuda_cache] = sources.map(|(variant, name)| {
        let out = computer.path(&format!("target/engine-{variant}/release/build/{name}/out"));
        fs::create_dir_all(out.join("whisper.cpp")).unwrap();
        fs::create_dir(out.join("build")).unwrap();
        let cache = out.join("build/CMakeCache.txt");
        fs::write(&cache, "").unwrap();
        cache
    });
    let discarded = || -> Vec<&str> {
        assert_eq!(computer.install(&[]).code, 0);
        let calls = computer.calls();
        fs::remove_file(computer.path("calls")).unwrap();
        let clean = "cargo clean --release -p whisper-rs-sys\nin target/engine";
        let is_discarded = |variant: &&str| calls.contains(&format!("{clean}-{variant}\ncargo build"));
        ["cpu", "cuda"].into_iter().filter(is_discarded).collect()
    };

    // Nobody knows with which compilers these were built.
    assert_eq!(discarded(), ["cpu", "cuda"]);
    assert!(discarded().is_empty());
    computer.has("nvidia-smi", "echo 12.0");
    assert_eq!(discarded(), ["cuda"]);
    computer.has("nvcc", "echo 'Build cuda_13.2'");
    assert_eq!(discarded(), ["cuda"]);
    computer.has("c++", "echo 16.1.0");
    assert_eq!(discarded(), ["cpu", "cuda"]);
    assert!(discarded().is_empty());

    // The copy of the sources was interrupted.
    fs::remove_file(cpu_cache).unwrap();
    assert_eq!(discarded(), ["cpu"]);
    fs::remove_file(cuda_cache).unwrap();
    assert_eq!(discarded(), ["cpu", "cuda"]);
}

#[test]
fn missing_packages_are_installed() {
    let computer = Computer::new();
    computer.has("pacman", r#"case "$2" in xclip | libpulse) exit 1 ;; esac"#);
    assert_eq!(computer.install(&[]).code, 0);
    let calls = computer.calls();
    assert!(calls.contains("sudo pacman -S --needed --noconfirm xclip libpulse\n"), "{calls}");
}

/// The package with the CUDA toolkit sets the variable, but only for logins that come after it.
#[test]
fn cuda_gets_the_compiler_that_its_package_names() {
    let computer = Computer::new();
    fs::write(computer.path(".bash_profile"), "echo Welcome\nexport NVCC_CCBIN=/usr/bin/g++-14\n").unwrap();
    computer.has("cargo", r#"echo "compiler: $NVCC_CCBIN" >> "$CALLS""#);
    assert_eq!(computer.install(&[]).code, 0);
    let calls = computer.calls();
    assert!(calls.contains("--features cuda\ncompiler: /usr/bin/g++-14\n"), "{calls}");
}
