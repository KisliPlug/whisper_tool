//! Gives the Windows program its icon, its version data and its manifest.

use std::env;
use std::io;

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=windows");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set("ProductName", "Whisper Screen Tools")
        // The name that Task Manager shows.
        .set("FileDescription", "Whisper Screen Tools")
        .set_icon("windows/whisper-tool.ico")
        .set_manifest_file("windows/whisper-tool.manifest")
        .compile_for("whisper-tool")
}
