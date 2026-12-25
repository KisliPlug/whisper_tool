//! `install.ps1` with stand-ins for the programs that it starts.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test fails by a panic")]

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;

use tempfile::TempDir;

/// Only a proxy can be asked for it, so a script that uses none downloads nothing here.
const SERVER: &str = "files.invalid";

/// The script in a folder where everything has been built already.
fn repository() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let path = |name: &str| folder.path().join(name);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../install.ps1");
    let script = fs::read_to_string(script).unwrap().replace("files.pythonhosted.org", SERVER);
    fs::write(path("install.ps1"), script).unwrap();
    fs::create_dir(path("tools")).unwrap();
    fs::create_dir_all(path("target/release")).unwrap();
    fs::write(path("tools/cargo.cmd"), "@exit /b 0").unwrap();
    for result in ["whisper-tool.exe", "whisper_tool.pdb", "whisper-annotator.exe"] {
        fs::write(path("target/release").join(result), "").unwrap();
    }
    folder
}

fn install(repository: &Path, proxy: SocketAddr) -> Output {
    let search_path = format!("{};{}", repository.join("tools").display(), env::var("PATH").unwrap());
    Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(repository.join("install.ps1"))
        .arg("-NoCuda")
        .env("PATH", search_path)
        .env("LOCALAPPDATA", repository)
        .env("HTTPS_PROXY", proxy.to_string())
        .env_remove("ENGINE_TARGET")
        // When a newer PowerShell has started the test, this leads to modules that do not fit.
        .env_remove("PSModulePath")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The first line of the first request. The proxy refuses it and is gone then.
fn first_request(proxy: &TcpListener) -> String {
    let (mut client, _) = proxy.accept().unwrap();
    let mut request = String::new();
    BufReader::new(&client).read_line(&mut request).unwrap();
    client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").unwrap();
    request
}

/// cargo uses it by itself. Windows PowerShell looks only at the settings of Windows.
#[test]
fn downloads_go_through_the_proxy_of_the_environment() {
    let repository = repository();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = proxy.local_addr().unwrap();
    let request = thread::spawn(move || first_request(&proxy));
    let output = install(repository.path(), address);
    // Ends the wait when nobody has asked the proxy. Otherwise it is gone.
    let _ = TcpStream::connect(address);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(request.join().unwrap(), format!("CONNECT {SERVER}:443 HTTP/1.1\r\n"), "{errors}");
    assert_eq!(output.status.code(), Some(1));
}
