//! Where the program and its clients meet.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The settings that decide where the socket is. Empty ones count as unset.
#[derive(Clone, Debug, Default)]
pub struct SocketEnvironment {
    /// `WHISPER_TOOL_SOCKET`: the whole path, for a second installation.
    pub override_path: Option<OsString>,
    /// `XDG_RUNTIME_DIR`: a folder that belongs to the user alone.
    pub runtime_dir: Option<OsString>,
    pub uid: u32,
}

#[cfg(unix)]
impl SocketEnvironment {
    pub fn current() -> Self {
        Self {
            override_path: std::env::var_os("WHISPER_TOOL_SOCKET"),
            runtime_dir: std::env::var_os("XDG_RUNTIME_DIR"),
            uid: rustix::process::getuid().as_raw(),
        }
    }
}

pub fn socket_path(environment: &SocketEnvironment) -> PathBuf {
    let path = present(&environment.override_path).map_or_else(
        || {
            let folder = present(&environment.runtime_dir).unwrap_or(Path::new("/tmp"));
            folder.join(format!("whisper-tool.{}.sock", environment.uid))
        },
        Path::to_owned,
    );
    // Drops doubled slashes and one at the end, with which the system would not find the socket.
    path.components().collect()
}

fn present(setting: &Option<OsString>) -> Option<&Path> {
    setting.as_deref().filter(|setting| !setting.is_empty()).map(Path::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slash_at_the_end_is_dropped() {
        let override_path = Some("/run/a.sock/".into());
        let path = socket_path(&SocketEnvironment { override_path, ..SocketEnvironment::default() });
        assert!(path.to_string_lossy().ends_with("a.sock"), "{path:?}");
    }
}
