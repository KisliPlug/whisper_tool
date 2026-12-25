//! Compiles PortAudio for Windows. Linux uses the library of the system.

use std::env;
use std::path::Path;

const PORTAUDIO: &str = "vendor/portaudio";
/// Compared with the declarations in `bindings.rs` by a test. The linker leaves it out of the program.
const LAYOUT: &str = "src/portaudio/layout.c";

const INCLUDE_FOLDERS: &[&str] = &["include", "src/common", "src/os/win"];

const SOURCES: &[&str] = &[
    "src/common/pa_allocation.c",
    "src/common/pa_converters.c",
    "src/common/pa_cpuload.c",
    "src/common/pa_debugprint.c",
    "src/common/pa_dither.c",
    "src/common/pa_front.c",
    "src/common/pa_process.c",
    "src/common/pa_ringbuffer.c",
    "src/common/pa_stream.c",
    "src/common/pa_trace.c",
    "src/hostapi/dsound/pa_win_ds.c",
    "src/hostapi/dsound/pa_win_ds_dynlink.c",
    "src/hostapi/wasapi/pa_win_wasapi.c",
    "src/hostapi/wdmks/pa_win_wdmks.c",
    "src/hostapi/wmme/pa_win_wmme.c",
    "src/os/win/pa_win_coinitialize.c",
    "src/os/win/pa_win_hostapis.c",
    "src/os/win/pa_win_util.c",
    "src/os/win/pa_win_waveformat.c",
    "src/os/win/pa_win_wdmks_utils.c",
    "src/os/win/pa_x86_plain_converters.c",
];

const HOST_APIS: &[(&str, &str)] = &[
    ("PA_USE_WMME", "1"),
    ("PA_USE_DS", "1"),
    ("PA_USE_WASAPI", "1"),
    ("PA_USE_WDMKS", "1"),
    ("PA_USE_ASIO", "0"),
    ("PA_USE_SKELETON", "0"),
];

const SWITCHES: &[&str] = &[
    "PA_LITTLE_ENDIAN",
    "PAWIN_USE_WDMKS_DEVICE_INFO",
    "PAWIN_USE_DIRECTSOUNDFULLDUPLEXCREATE",
    "UNICODE",
    "_UNICODE",
    "_CRT_SECURE_NO_WARNINGS",
    // A failed `assert` would end the whole application, in debug builds too.
    "NDEBUG",
];

const SYSTEM_LIBRARIES: &[&str] = &["advapi32", "ole32", "setupapi", "user32", "uuid", "winmm"];

fn main() {
    for path in ["build.rs", LAYOUT, PORTAUDIO] {
        println!("cargo:rerun-if-changed={path}");
    }
    // `cfg!(windows)` would describe the computer that builds, not the one the program is for.
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        compile_portaudio();
    } else {
        println!("cargo:rustc-link-lib=portaudio");
    }
}

fn compile_portaudio() {
    let root = Path::new(PORTAUDIO);
    let mut build = cc::Build::new();
    build.includes(INCLUDE_FOLDERS.iter().map(|folder| root.join(folder)));
    build.files(SOURCES.iter().map(|file| root.join(file)));
    build.file(LAYOUT);
    for (host_api, enabled) in HOST_APIS {
        build.define(host_api, *enabled);
    }
    for switch in SWITCHES {
        build.define(switch, None);
    }
    build.warnings(false).compile("portaudio");
    for library in SYSTEM_LIBRARIES {
        println!("cargo:rustc-link-lib={library}");
    }
}
