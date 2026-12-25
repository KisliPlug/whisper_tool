//! Paths as the user writes them.

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

/// The environment variables with the home folder and the name of the user.
const HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
const USER: &str = if cfg!(windows) { "USERNAME" } else { "USER" };

/// Replaces `~` or `~name` at the beginning by a home folder.
///
/// Variables such as `%APPDATA%` are not replaced. An empty text is the current folder.
pub fn expand_user(path: &str) -> PathBuf {
    expand(path, home_folder(|name| env::var_os(name)).as_deref(), env::var_os(USER).as_deref())
}

/// The home folder according to the environment. `variable` looks up one variable.
pub fn home_folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    path_in(variable, HOME)
}

/// The path in an environment variable. An empty variable counts as a missing one.
pub fn path_in(variable: impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    variable(name).filter(|path| !path.is_empty()).map(PathBuf::from)
}

fn expand(path: &str, home: Option<&Path>, user: Option<&OsStr>) -> PathBuf {
    let mut components = Path::new(path).components().peekable();
    let mut expanded = PathBuf::new();
    if let (Some(Component::Normal(first)), Some(home)) = (components.peek(), home)
        && let Some(folder) = home_of(&first.to_string_lossy(), home, user)
    {
        components.next();
        expanded = folder;
    }
    expanded.extend(components.filter(|component| *component != Component::CurDir));
    if expanded.as_os_str().is_empty() { PathBuf::from(".") } else { expanded }
}

/// The folder that `~` or `~name` stands for, `home` being the one of `user`.
fn home_of(word: &str, home: &Path, user: Option<&OsStr>) -> Option<PathBuf> {
    let name = word.strip_prefix('~')?;
    if name.is_empty() || user.is_some_and(|user| *user == *name) {
        return Some(home.to_owned());
    }
    // Home folders lie side by side. Whether this holds here can be seen from the own one.
    (user.is_some() && home.file_name() == user).then(|| home.with_file_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_needs_home_folders_that_are_named_after_their_users() {
        let home = Path::new("homes").join("me");
        let expand = |path, user| expand(path, Some(&home), user);
        let me = Some(OsStr::new("me"));
        assert_eq!(expand("~me/x", me), home.join("x"));
        assert_eq!(expand("~you/x", me), Path::new("homes").join("you").join("x"));
        for user in [None, Some(OsStr::new("somebody"))] {
            assert_eq!(expand("~/x", user), home.join("x"));
            assert_eq!(expand("~you/x", user), Path::new("~you").join("x"));
        }
    }

    /// Windows does this when the folder existed already, for example for an account of another company.
    #[test]
    fn a_home_folder_may_have_another_name_than_its_user() {
        let home = Path::new("homes").join("me.COMPANY");
        let expand = |path| expand(path, Some(&home), Some(OsStr::new("me")));
        assert_eq!(expand("~me/x"), home.join("x"));
        assert_eq!(expand("~you/x"), Path::new("~you").join("x"));
    }

    #[test]
    fn without_a_home_folder_the_path_stays() {
        assert_eq!(expand("~/x", None, None), Path::new("~").join("x"));
        assert_eq!(home_folder(|_| None), None);
        assert_eq!(home_folder(|_| Some(OsString::new())), None);
        assert_eq!(home_folder(|name| Some(name.into())), Some(PathBuf::from(HOME)));
    }

    #[cfg(windows)]
    #[test]
    fn recorded_paths_are_expanded_as_before() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "expanduser_windows") {
            let path = case.input.as_str().unwrap();
            let expanded = expand(path, Some(Path::new(r"C:\Users\tester")), Some(OsStr::new("tester")));
            assert_eq!(expanded.to_str(), case.output["path"].as_str(), "case {}: {path}", case.index);
        }
    }
}
