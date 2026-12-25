//! Which programs a voice command may end.

use std::io;

/// Part of a program name: 2 to 64 characters out of `a` to `z`, `0` to `9`, `_` and `-`.
///
/// Nothing else can reach the operating system, whatever has been recognized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessTarget(String);

impl ProcessTarget {
    pub fn new(name: &str) -> Option<Self> {
        let valid = (2..=64).contains(&name.len()) && name.chars().all(is_allowed);
        valid.then(|| Self(name.to_owned()))
    }

    /// Drops the characters that are not allowed, for example the full stop of `Notepad.exe`.
    pub fn sanitize(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        Self::new(&name.chars().filter(|character| is_allowed(*character)).collect::<String>())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_allowed(character: char) -> bool {
    matches!(character, 'a'..='z' | '0'..='9' | '_' | '-')
}

pub trait ProcessKiller: Send + Sync {
    /// Ends every program whose name contains the target, with everything it has started, and returns
    /// the names. This program and its own children are left alone.
    fn kill_matching(&self, target: &ProcessTarget) -> io::Result<Vec<String>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_names_are_accepted() {
        for name in ["no", "notepad", "my_app-2", &"a".repeat(64)] {
            assert_eq!(ProcessTarget::new(name).unwrap().as_str(), name);
        }
        for name in ["", "a", "Notepad", "a b", "a*", "a'b", "блокнот", &"a".repeat(65)] {
            assert_eq!(ProcessTarget::new(name), None, "{name}");
        }
    }

    #[test]
    fn recorded_names_are_sanitized_as_before() {
        for case in tool_fixtures::load(env!("CARGO_MANIFEST_DIR"), "commands_sanitize") {
            let target = ProcessTarget::sanitize(case.input.as_str().unwrap());
            assert_eq!(
                target.as_ref().map(ProcessTarget::as_str),
                case.output.as_str(),
                "case {}",
                case.index
            );
        }
    }
}
