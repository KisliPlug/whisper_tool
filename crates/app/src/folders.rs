//! Where the program finds and keeps its files.

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::io;
use std::path::{self, Path, PathBuf};

use tool_core::paths::{home_folder, path_in};
use tool_os::command::find_program;

const CONFIG: &str = "config.yaml";
/// The folder of the programs.
const PROGRAMS: &str = "bin";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// Contains `config.yaml` and the programs.
    pub installation: PathBuf,
    pub logs: PathBuf,
    /// Contains the downloaded speech models.
    pub models: PathBuf,
    /// The program ends when somebody creates this file.
    pub stop_file: PathBuf,
    /// Contains the microphone that is used instead of the configured one.
    pub microphone_file: PathBuf,
}

impl Folders {
    /// `program` is the path of the running program. `variable` looks up one environment variable.
    pub fn find(program: &Path, variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let installation = installation_folder(program);
        let home = home_folder(&variable).unwrap_or_else(|| installation.clone());
        let user = if cfg!(windows) {
            UserFolders::on_windows(&variable, home)
        } else {
            UserFolders::on_linux(&variable, &home)
        };
        Self::new(installation, &user, variable)
    }

    fn new(installation: PathBuf, user: &UserFolders, variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let state_file = |name, default| path_in(&variable, name).unwrap_or_else(|| user.state.join(default));
        Self {
            logs: installation.join("logs"),
            models: user.data.join("models"),
            stop_file: state_file("WHISPER_SHUTDOWN_FILE", "whisper.shutdown"),
            microphone_file: state_file("WHISPER_INPUT_DEVICE_FILE", "whisper.input_device"),
            installation,
        }
    }

    /// `named` is the path that the user has given, from the current folder on. Without it the installation has one.
    pub fn config(&self, named: Option<&Path>) -> io::Result<PathBuf> {
        named.map_or_else(|| Ok(self.installation.join(CONFIG)), path::absolute)
    }

    /// The speech recognition for CUDA, if it is installed, and the one for the processor.
    pub fn engine_programs(&self) -> (Option<PathBuf>, PathBuf) {
        let engine = |folder| self.programs().join(folder).join(executable("whisper-engine"));
        let cuda = engine("engine-cuda");
        (cuda.is_file().then_some(cuda), engine("engine-cpu"))
    }

    /// The video converter: the installed one, or else the one in `PATH`.
    pub fn ffmpeg(&self) -> Option<PathBuf> {
        let installed = self.programs().join(executable("ffmpeg"));
        if installed.is_file() { Some(installed) } else { find_program("ffmpeg") }
    }

    pub fn picture_editor(&self) -> PathBuf {
        self.programs().join(executable("whisper-annotator"))
    }

    fn programs(&self) -> PathBuf {
        self.installation.join(PROGRAMS)
    }
}

/// The nearest folder above the program that contains the configuration. Without one it is the folder above `bin`,
/// or that of a program that lies elsewhere.
fn installation_folder(program: &Path) -> PathBuf {
    let own_folder = program.parent().unwrap_or(program);
    let configured = own_folder.ancestors().find(|folder| folder.join(CONFIG).is_file());
    let is_programs = own_folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROGRAMS));
    let usual = own_folder.parent().filter(|_| is_programs);
    configured.or(usual).unwrap_or(own_folder).to_owned()
}

fn executable(name: &str) -> String {
    format!("{name}{EXE_SUFFIX}")
}

/// Where the files of this user belong. On Windows it is one folder.
struct UserFolders {
    state: PathBuf,
    data: PathBuf,
}

impl UserFolders {
    fn on_windows(variable: impl Fn(&str) -> Option<OsString>, home: PathBuf) -> Self {
        let folder = path_in(variable, "LOCALAPPDATA").unwrap_or(home).join("WhisperScreenTools");
        Self { state: folder.clone(), data: folder }
    }

    fn on_linux(variable: impl Fn(&str) -> Option<OsString>, home: &Path) -> Self {
        let folder = |name, default| {
            path_in(&variable, name).unwrap_or_else(|| home.join(default)).join("whisper-screen-tools")
        };
        Self {
            state: folder("XDG_STATE_HOME", ".local/state"),
            data: folder("XDG_DATA_HOME", ".local/share"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    /// An installation folder with some empty files.
    fn installation(files: &[&str]) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        for file in files {
            let path = folder.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        folder
    }

    fn folders_of(program: &Path) -> Folders {
        Folders::find(program, |_| None)
    }

    #[test]
    fn the_installation_is_the_nearest_folder_with_a_configuration() {
        let root = installation(&["config.yaml", "inner/config.yaml", "inner/bin/deep/program"]);
        let folders = folders_of(&root.path().join("inner/bin/deep/program"));
        assert_eq!(folders.installation, root.path().join("inner"));
        assert_eq!(folders.logs, root.path().join("inner").join("logs"));
        assert_eq!(folders_of(&root.path().join("bin/program")).installation, root.path());
    }

    #[test]
    fn an_installation_without_a_configuration_works() {
        let engine = format!("bin/engine-cpu/{}", executable("whisper-engine"));
        let root = installation(&[&engine]);
        let folders = folders_of(&root.path().join("bin/program"));
        assert_eq!(folders.installation, root.path());
        assert_eq!(folders.engine_programs(), (None, root.path().join(engine)));

        let program = Path::new("no such folder").join("program");
        assert_eq!(folders_of(&program).installation, Path::new("no such folder"));
    }

    #[test]
    fn a_named_configuration_belongs_to_the_current_folder() {
        let folders = folders_of(Path::new("installation/program"));
        assert_eq!(folders.config(None).unwrap(), Path::new("installation").join(CONFIG));
        let named = folders.config(Some(Path::new("my.yaml"))).unwrap();
        assert_eq!(named, std::env::current_dir().unwrap().join("my.yaml"));
    }

    #[test]
    fn the_recognition_for_cuda_may_be_missing() {
        let engine = |folder: &str| format!("bin/{folder}/{}", executable("whisper-engine"));
        let cpu_only = installation(&["config.yaml", &engine("engine-cpu")]);
        let programs = folders_of(&cpu_only.path().join("bin/program")).engine_programs();
        assert_eq!(programs, (None, cpu_only.path().join(engine("engine-cpu"))));

        let both = installation(&["config.yaml", &engine("engine-cpu"), &engine("engine-cuda")]);
        let programs = folders_of(&both.path().join("bin/program")).engine_programs();
        let expected =
            (Some(both.path().join(engine("engine-cuda"))), both.path().join(engine("engine-cpu")));
        assert_eq!(programs, expected);
    }

    #[test]
    fn an_installed_video_converter_wins_over_the_one_in_the_search_path() {
        let ffmpeg = format!("bin/{}", executable("ffmpeg"));
        let root = installation(&["config.yaml", &ffmpeg]);
        let folders = folders_of(&root.path().join("bin/program"));
        assert_eq!(folders.ffmpeg(), Some(root.path().join(ffmpeg)));
    }

    #[test]
    fn files_of_the_user_lie_together() {
        let home = tempfile::tempdir().unwrap();
        let folders = Folders::find(Path::new("program"), |name| {
            ["USERPROFILE", "HOME"].contains(&name).then(|| home.path().into())
        });
        for (path, name) in [(folders.stop_file, "whisper.shutdown"), (folders.models, "models")] {
            assert!(path.starts_with(home.path()) && path.ends_with(name), "{}", path.display());
        }
    }

    #[test]
    fn the_stop_file_may_lie_elsewhere() {
        let folders = Folders::find(Path::new("program"), |name| {
            (name == "WHISPER_SHUTDOWN_FILE").then(|| "D:/run/stop".into())
        });
        assert_eq!(folders.stop_file, Path::new("D:/run/stop"));
        assert!(folders.microphone_file.ends_with("whisper.input_device"));
    }

    #[test]
    fn recorded_microphone_files_are_found_again() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "default_override_path") {
            let on_windows = case.input["platform"] == "win32";
            if on_windows && !cfg!(windows) {
                // These paths make sense on Windows only. The others can be read everywhere.
                continue;
            }
            let variable = |name: &str| case.input["env"][name].as_str().map(OsString::from);
            let home = PathBuf::from(case.input["home"].as_str().unwrap());
            let user = if on_windows {
                UserFolders::on_windows(variable, home)
            } else {
                UserFolders::on_linux(variable, &home)
            };
            let folders = Folders::new(PathBuf::new(), &user, variable);
            assert_eq!(
                folders.microphone_file,
                Path::new(case.output.as_str().unwrap()),
                "case {}",
                case.index
            );
        }
    }
}
