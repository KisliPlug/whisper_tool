# Whisper Screen Tools

Dictation into any window, spoken commands, focus protection, screenshots, an image editor and region video, all on global
hotkeys. Written in Rust, for Windows and for Linux with Hyprland.

Hold a key and talk: the text appears in the window you are working in. Tap a key and mark a region of the screen: the
picture or the video of it is saved, and its path is on the clipboard.

- [Install on Windows](#installation-windows) or [on Linux](#installation-linux), then [run it](#run). [Update](#update) it later.
- [Hotkeys](#default-hotkeys), [settings](#configuration-reference), [troubleshooting](#troubleshooting).

## Features

- Push-to-talk dictation with [whisper.cpp](https://github.com/ggml-org/whisper.cpp), on an NVIDIA card or on the processor.
  Nothing you say leaves the computer.
- Voice command key: `task kill <app>`.
- Focus lock against programs that push themselves in front of you.
- Screenshot of a region, on Windows on a frozen picture of all monitors.
- Image editor with notes, drawing tools and text. It saves `screenshot.png` and `annotations.json` for later review.
- Region video as `recording.gif`, `recording.mp4` and `frames.png`, a labelled sheet of frames (Windows).
- Tray icon with a microphone menu and logs, recording indicator with a live level (Windows).
- Optional check of HTTP addresses every 3, 5 or 10 minutes.

## Requirements

| | Windows 10/11 | Linux |
|---|---|---|
| Desktop | any | Hyprland: everything except region video. X11: dictation, clipboard and paste |
| To build | [Git](https://git-scm.com), [Rust](https://rustup.rs) 1.97 or newer, Visual Studio 2022 or its Build Tools with *Desktop development with C++* | the packages listed under [Installation (Linux)](#installation-linux) |
| Graphics card | optional: NVIDIA GTX 16, RTX 20 or newer with a current driver | the same |
| Disk | about 5 GB while building, 1 GB of it stays in use; 0.3 to 3 GB for the speech model | the same |

## Installation (Windows)

```powershell
git clone https://github.com/KisliPlug/whisper_tool.git
cd whisper_tool
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1
```

The script downloads the build tools it needs (about 0.5 GB with NVIDIA support) into `%LOCALAPPDATA%\WhisperScreenTools`,
checks their SHA-256, builds everything and puts the programs into `bin\`. It installs nothing system-wide and changes no
system setting. The part for NVIDIA cards takes 10 to 40 minutes to build and fits only the card in this PC: run the script
again when you change the card. For older cards it leaves this part out by itself, and with `-NoCuda` for every card.

After the script you may delete the folders `target` and `%LOCALAPPDATA%\WhisperScreenTools\toolchain-1`; the next run fills
them again.

On another PC run the script again instead of copying the folder: the speech recognition is built for the processor and the
card of this one. Copied programs also need the
[Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist), which the build tools
bring along.

Behind a proxy set `HTTPS_PROXY` before you run the script. The installed program finds the proxy in the settings of Windows by
itself.

The speech model is downloaded at the first start: 1.6 GB for `large-v3-turbo`, which `config.yaml` asks for. **Without an
NVIDIA card this model is too slow for dictation.** Set `model_size: "small"` and `compute_type: "int8"` before the first start
(0.3 GB), see [Speed and quality](#speed-and-quality).

## Installation (Linux)

On Arch the script installs the packages with pacman and builds everything:

```bash
git clone https://github.com/KisliPlug/whisper_tool.git
cd whisper_tool
./install.sh             # with NVIDIA support if there is a card
./install.sh --no-cuda   # processor only
```

On other distributions install the packages under their local names and take the build steps from `install.sh`:

| For | Arch packages |
|---|---|
| building | `base-devel cmake ninja clang portaudio`, Rust, `cuda` for NVIDIA support |
| clipboard, screenshots | `wl-clipboard grim slurp` (X11: `xclip` or `xsel`) |
| popups, beeps | `libnotify libpulse` |
| pasting | `wtype` (Wayland only) or `ydotool` |
| image editor | `libglvnd libxkbcommon` |

`ydotool` needs its service and access to `/dev/uinput`:

```bash
sudo modprobe uinput
sudo chown $USER /dev/uinput
ydotoold &
```

Without `wtype` and `ydotool` dictation still works, but the text only goes to the clipboard.

## Update

[Stop](#run) the program, fetch the new version and run the installation script again:

```bash
git pull --autostash
```

`--autostash` keeps your changes of `config.yaml` and `endpoints.json`. If Git reports a conflict in `config.yaml`, open the
file: the new lines stand below `<<<<<<<`, yours below `=======`. Keep the ones you want, delete the others and the lines with
these marks and `>>>>>>>`, and tell Git that this is settled:

```bash
git restore --staged config.yaml
git stash drop
```

## Coming from the Python version

1. Stop the old program: `Stop Whisper` in its tray menu, `./run.sh stop` on Linux, or close the window in which
   `python main.py` runs. Next to the old tray program the new one ends again at once; next to a `python main.py` both answer
   to every key.
2. [Update](#update) the folder and run the installation script. The branch `linux-port` gets no more updates, and its
   `config.yaml` has names of its own for the hotkeys (`super+b` and so on) and a smaller model. To change over to `master` and
   keep these settings together with your own, run there:

   ```bash
   cp config.yaml ../whisper-config.yaml
   git restore config.yaml
   git switch master
   git pull --autostash
   cp ../whisper-config.yaml config.yaml
   ```

3. Windows: create the shortcuts [again](#windows). The old ones have lost their script.
4. Linux: in the configuration of Hyprland replace `venv/bin/python <folder>/main.py --trigger` by
   `<folder>/bin/whisper-tool --trigger`, see [below](#linux-hotkeys-via-hyprland). The old lines do nothing any more and say
   nothing either.
5. Delete what only the old program needed: the folders `venv` or `.venv`, `node_modules`, `dist`, `app` and `tests`, and the
   models with `faster-whisper` in their names in `~/.cache/huggingface/hub`, unless another program uses them.

`config.yaml`, `endpoints.json` and the chosen microphone stay valid. The speech model is downloaded once more, because
whisper.cpp reads another file format. If you have not set `model_size` yourself, it is now `large-v3-turbo` instead of
`medium`. Without an NVIDIA card set `small` and `int8` before the first start.

## Run

### Windows

Double-click `Start WHISPER.cmd`, or create shortcuts for the desktop and the Start menu once:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\install-tray-shortcut.ps1
```

The program has no window, only a tray icon: yellow while it starts or stops, green while it runs, red when it needs you.
Windows hides new icons behind the arrow next to the clock; drag this one out to see its color. The menu of the icon switches
the microphone, opens `activity.log`, the logs and the output folder, and restarts or stops the program. Restarting and
stopping close open image editors without saving.

The keys work as soon as the speech model is loaded, a few seconds after the start. **At the first start the model is
downloaded before that, which takes minutes, although the icon is green already.** The menu entry `Log: whisper stdout` shows
the progress and at the end `Model ready!`.

The speech recognition is a process of its own. If it crashes, it is started again; if that does not help, the icon turns red.
If the program cannot start at all, for example because of a mistake in `config.yaml`, a popup says why.

### Linux

```bash
./run.sh                 # in the foreground, Ctrl+C stops it
./run.sh --bg            # in the background, output goes to run.log
./run.sh status
./run.sh restart --bg
./run.sh stop
```

There is no icon and no recording indicator; popups and beeps say what happens. What this file says about Windows differs in
some points:

- Drag the mouse to mark a region. The screen is not frozen meanwhile.
- Text always goes through the clipboard, and the kind of window decides about the keys. `insert_mode` and `paste_hotkey` have
  no effect.
- The key for region video only answers with a message.

### Command line

The program is `bin\whisper-tool.exe`, on Linux `bin/whisper-tool`.

| Option | Effect |
|---|---|
| `--config FILE` | start with another configuration |
| `--list-input-devices` | list the microphones and leave |
| `--trigger NAME press\|release\|tap` | Linux: pass a hotkey on to the running program |

PowerShell does not wait for a program with a tray icon. To see the list before the next prompt:
`Start-Process -Wait -NoNewWindow bin\whisper-tool.exe --list-input-devices`.

### Linux hotkeys via Hyprland

On Linux the desktop passes the keys on: it starts a small client for each key, and the client talks to the running program
over a socket. Under X11 let your hotkey program run the same commands, one when the key goes down and one when it goes up.

Keys above F12 need the keyboard option `fkeys:basic_13-24`, as in the examples: without it most of them have other names, and
nothing happens. Commas separate several options. Under X11 `setxkbmap -option fkeys:basic_13-24` turns it on.

With `~/.config/hypr/hyprland.conf`:

```ini
$whisper = ~/path/to/whisper_tool/bin/whisper-tool --trigger

input:kb_options = fkeys:basic_13-24

# Hold to dictate, hold for a voice command
bind  = , F21, exec, $whisper f21 press
bindr = , F21, exec, $whisper f21 release
bind  = , F19, exec, $whisper f19 press
bindr = , F19, exec, $whisper f19 release

# Tap
bind  = , F17, exec, $whisper f17 tap
bind  = , F18, exec, $whisper f18 tap
bind  = CTRL, F17, exec, $whisper "ctrl+f17" tap
```

With the Lua configuration of Hyprland 0.55 and newer:

```lua
local whisper = "~/path/to/whisper_tool/bin/whisper-tool --trigger "

hl.config({ input = { kb_options = "fkeys:basic_13-24" } })

hl.bind("F21", hl.dsp.exec_cmd(whisper .. "f21 press"))
hl.bind("F21", hl.dsp.exec_cmd(whisper .. "f21 release"), { release = true })
hl.bind("F19", hl.dsp.exec_cmd(whisper .. "f19 press"))
hl.bind("F19", hl.dsp.exec_cmd(whisper .. "f19 release"), { release = true })
hl.bind("F17", hl.dsp.exec_cmd(whisper .. "f17 tap"))
hl.bind("F18", hl.dsp.exec_cmd(whisper .. "f18 tap"))
hl.bind("CTRL + F17", hl.dsp.exec_cmd(whisper .. '"ctrl+f17" tap'))
```

The name after `--trigger` is the text that `config.yaml` has for this action (`hotkey`, `command_hotkey`,
`focus_lock_hotkey`, `screen.*_hotkey`). It is only a label: the key itself is chosen in the configuration of Hyprland.

The socket is `$XDG_RUNTIME_DIR/whisper-tool.<uid>.sock`, or in `/tmp` without this variable. `WHISPER_TOOL_SOCKET`
sets another path.

## Default Hotkeys

| Action | Key |
|---|---|
| Dictation | hold `F21`, talk, release |
| Voice command | hold `F19`, talk, release |
| Focus lock on or off | `Ctrl+F17` |
| Region video | `F20` and click two corners; `F20` again stops |
| Screenshot | `F17` and click two corners |
| Screenshot with editor | `F18` and click two corners |
| Exit | tray icon, `Stop Whisper`; Linux: `./run.sh stop` |

All keys can be changed in `config.yaml`. On Windows these names are possible:

- `f1` to `f24`, `scroll lock`, `pause`, `insert`, `caps lock`, `num lock`, `left ctrl`, `right ctrl`, `left alt`,
  `right alt`, `left shift`, `right shift`;
- in front of them, each with a `+`: `ctrl` or `control`, `alt` or `menu`, `shift`, `win`, `super` or `meta`. An example is
  `ctrl+alt+pause`.

Letters and digits are not possible. The program in front sees the key as well, so choose one that it does not use.

## Voice Input

Hold the key, wait for the beep, talk, release. On Windows an indicator also shows that the recording runs. Without either of
them nothing is recorded: the phrase before is still being processed, or the speech model is still being loaded.

The text is copied to the clipboard and pasted into the window that was in front when you pressed the key. If that window is
no longer in front and cannot be brought back, nothing is pasted into another one: the text stays on the clipboard and a
popup says so.

```yaml
hotkey: "f21"
input_device: null
language: "auto"
allowed_languages: ["ru", "en"]
model_size: "large-v3-turbo"
device: "auto"
compute_type: "float16"
beam_size: 1
insert_mode: "clipboard"
paste_hotkey: "ctrl_shift_v"
```

`input_device` is `null` for the default microphone of the system, a part of a device name, or a number from
`--list-input-devices`. Names are better: the numbers change whenever a headset connects. If the microphone is missing or
busy, the next working one is used, and the recording indicator shows which one that is. The one you wanted is tried again
when there was no recording for `input_keepalive_ms` (15 seconds), or when a microphone has come or gone.

The tray menu changes the microphone without a restart. What you choose there counts more than `input_device`, also after a
restart, until you choose `Use config.yaml`.

`paste_hotkey` (Windows) is `ctrl_shift_v` for terminals, `ctrl_v` for editors and browsers, `shift_insert` for most of both
and for remote desktop.

### Speed and quality

`model_size`, `compute_type` and `beam_size` set the balance:

| For | `model_size` | `compute_type` | `beam_size` |
|---|---|---|---|
| NVIDIA card (as shipped) | `large-v3-turbo` | `float16` | `1` |
| NVIDIA card, best quality | `large-v3` | `float16` | `5` |
| processor, fast | `small` | `int8` | `1` |
| processor, better quality | `medium` | `int8` | `1` |

- Models: `tiny`, `base`, `small`, `medium`, `large-v3-turbo` (short: `turbo`), `large-v3`; `large-v1` and `large-v2` too. The
  first four also exist for English only, for example `small.en`. The path of a whisper.cpp model file (`.bin`) works as well.
- `tiny` and `base` are too weak for Russian. The `large` models are too slow for dictation on a processor.
- `float16` and `float32` use the full weights, `int8` and `int8_float16` smaller, rounded ones, which exist for every model but
  `large-v1`. On a processor `float16` means `int8`.
- With several `allowed_languages` the program expects the language of the phrase before. The first phrase in another one
  takes up to twice as long.
- `device: auto` takes the NVIDIA card and falls back to the processor when it cannot be used. `activity.log` says which one
  it was.
- Models are kept in `%LOCALAPPDATA%\WhisperScreenTools\models`, on Linux in `~/.local/share/whisper-screen-tools/models`.
  They are downloaded once and checked against a known SHA-256. After that no network is needed.

[Measurements](docs/rtx-asr-benchmark.md) of several models (in Russian) led to the choice of `large-v3-turbo`.

## Voice Commands

Hold the command key, say the command, release. There is one command on purpose:

```text
task kill <app>
```

for example `task kill revit` or `task kill chrome`. Common names are understood in Russian too. **The command ends every
program whose name contains the word, at once and without saving**, together with everything that these programs have started.
The program never ends its own processes. The command is recognized in the language of `command_language`:

```yaml
command_hotkey: "f19"
command_language: "en"
```

## Focus Lock

Keeps other programs from taking the focus while you type or dictate. Without the lock Revit, for example, comes to the
front when it has finished something.

- Windows: sets `SPI_SETFOREGROUNDLOCKTIMEOUT`, so that such a program only blinks in the taskbar.
- Hyprland: switches `misc:focus_on_activate` off.

The previous value is restored at exit.

```yaml
focus_lock_hotkey: "ctrl+f17"
focus_lock_auto_enable: true
```

## Screen Recording

Tap the video key and click two corners of a region: the recording starts. Tap the key again to stop. The folder gets
`recording.gif`, `recording.mp4` and `frames.png`, and its path is copied to the clipboard. Frames are written to disk while
recording, so a long video does not fill the memory, and the recording ends by itself before the drive is full.

The MP4 needs `ffmpeg`. On Windows `install.ps1` puts it into `bin\`; otherwise the one in `PATH` is used. Without it the
other two files are still saved.

Region video works on Windows only.

```yaml
screen:
  video_hotkey: "f20"
  video_fps: 15
  output_dir: "~/Documents/records"
```

## Screenshots

Tap the screenshot key and click two corners of a region on the frozen picture; `Escape` cancels. The picture covers all
monitors, and the region may cross from one to another. It is saved as `screenshot.png` in a folder of its own, and its path
is copied to the clipboard.

The second key opens the region in the image editor. The editor starts while you still mark the region, so it is there at
once afterwards; when you cancel, it ends unseen. You can have several editors open at the same time and go on taking
screenshots.

```yaml
screen:
  screenshot_hotkey: "f17"
  screenshot_edit_hotkey: "f18"
```

## Image Annotator

| Button | Result | Clipboard |
|---|---|---|
| `Save`, `Ctrl+S` | folder with the untouched `screenshot.png` and with `annotations.json` | path of the folder |
| `PNG` | one picture with the drawings for each note, directly in the output folder: `screenshot_<time>.png`, for several notes `screenshot_<note>_<time>.png` | path of the first picture |
| `Copy`, `Ctrl+Shift+S` | the same pictures | the pictures as files, ready to paste (Linux: the first picture) |
| `Cancel`, or closing the window | nothing is saved | unchanged |

The tools are on the left, the notes, colors, sizes and the buttons for saving on the right, zoom and undo at the bottom. A
picture can have several notes. Each has a name, a text and its own drawings.

| Action | Control |
|---|---|
| Tools | `S` select, `P` pen, `L` line, `A` arrow, `R` rectangle, `G` triangle, `C` ellipse, `T` text |
| Tool wheel | `Space`, the last button on the left, or the round button on the picture, which you can move |
| Move the view | hold the middle mouse button, turn the mouse wheel, or press the arrow keys |
| Zoom | `Ctrl+wheel`, `Ctrl++`, `Ctrl+-`, `Ctrl+0` for 100 % |
| Undo, redo | `Ctrl+Z`, `Ctrl+Y` |
| Copy, cut, paste drawings | `Ctrl+C`, `Ctrl+X`, `Ctrl+V` |
| Delete the selection | `Delete` or `Backspace` |
| Drop the selection | `Escape` |

The wheel has all of it beside the picture: tools, colors, stroke width, text size, grid and snapping. The keys work with any
keyboard layout. While you type a text they write letters, of course.

A picture that is larger than the window is fitted into it at first. At 100 % the editor shows one point of the picture as
one point of the screen, also when Windows enlarges everything else.

The title of the window is `Whisper Screenshot Annotator`. A tiling window manager can use it to let the editor float.

## Annotation Metadata

`annotations.json` counts in pixels of the original screenshot:

```json
{
  "version": 1,
  "image": "screenshot.png",
  "size": { "width": 1280, "height": 720 },
  "coordinate_space": "screenshot_pixels",
  "notes": [
    {
      "id": 1,
      "name": "Note 1",
      "text": "User note text",
      "items": [
        {
          "id": 1,
          "type": "rectangle",
          "bbox": [420, 180, 610, 240],
          "color": "#ff2a2a",
          "color_name": "red",
          "width": 4
        }
      ]
    }
  ]
}
```

`bbox` is left, top, right, bottom. Every item has `id`, `type`, `color`, `color_name` and `bbox`, and depending on its type:

| `type` | Further fields |
|---|---|
| `rectangle`, `ellipse` | `width` of the stroke |
| `freehand`, `line`, `arrow`, `triangle` | `width` and `points`, a list of `[x, y]` |
| `text` | `xy`, `text` and `font_size` |

## Configuration Reference

`config.yaml` lies next to the `bin` folder. For a missing key the default in this table counts; the file that comes with the
program differs from it in several lines. A value of the wrong kind is reported at the start with the name of the key. A
misspelt key is not reported: its default counts.
`Restart Whisper` in the tray menu reads the file again; it closes open image editors without saving.

| Key | Default | Meaning |
|---|---|---|
| `hotkey` | `f21` | dictation key |
| `command_hotkey` | `f19` | voice command key |
| `command_language` | `en` | language of the voice commands |
| `focus_lock_hotkey` | `ctrl+f17` | focus lock key |
| `focus_lock_auto_enable` | `false` | whether the focus lock is on from the start |
| `language` | `auto` | language of the dictation, or `auto` |
| `allowed_languages` | `[ru, en]` | what `auto` may choose from |
| `input_device` | `null` | microphone: `null` for the one of the system, part of a name, or a number |
| `input_sample_rate` | `auto` | recording rate of the microphone, or `auto` |
| `input_keepalive_ms` | `15000` | keep the microphone open after a recording, so that Bluetooth headsets answer at once |
| `model_size` | `medium` | see [Speed and quality](#speed-and-quality) |
| `device` | `auto` | `auto`, `cuda` or `cpu` |
| `compute_type` | `float16` | see [Speed and quality](#speed-and-quality) |
| `beam_size` | `5` | see [Speed and quality](#speed-and-quality) |
| `sample_rate` | `16000` | rate for the recognition, always `16000` |
| `min_duration` | `0.5` | shorter recordings are ignored, in seconds |
| `sound_feedback` | `true` | beeps of dictation and voice commands; the screen tools always beep |
| `insert_mode` | `typing` | Windows: `clipboard` pastes, `typing` types the text key by key |
| `paste_hotkey` | `ctrl_v` | Windows: `ctrl_v`, `ctrl_shift_v` or `shift_insert` |
| `endpoint_monitor_path` | `endpoints.json` | file with the addresses to check |
| `screen.enabled` | `true` | screen tools on or off |
| `screen.video_hotkey` | `f20` | region video key |
| `screen.screenshot_hotkey` | `f17` | screenshot key |
| `screen.screenshot_edit_hotkey` | `f18` | key for a screenshot with the editor |
| `screen.video_fps` | `15` | frames per second |
| `screen.output_dir` | `~/Documents/records` | folder for all captures and for `activity.log` |

### Address monitor

`endpoints.json` lists addresses that are checked in the background. A popup tells when one does not answer with status 200.
The file that comes with the program checks one address every 5 minutes; `"enabled": false` at its top switches all checks off.

```json
{
  "enabled": true,
  "default_interval_minutes": 5,
  "request_timeout_seconds": 8,
  "endpoints": [
    { "name": "Example", "url": "https://example.org/health", "interval_minutes": 5, "enabled": true }
  ]
}
```

Intervals are 3, 5 or 10 minutes. Changes of the file are picked up while the program runs.

## Development

```powershell
cargo test                                    # everything except crates/engine
cargo clippy --all-targets -- -D warnings
cargo build --release                         # target\release\whisper-tool.exe, whisper-measure.exe, whisper-annotator.exe
crates\engine\build.cmd cuda <toolchain>      # speech recognition; install.ps1 fills the toolchain folder
```

The image editor can be tried without the program. It takes a picture of the kind PPM and leaves its result in a folder:

```powershell
ffmpeg -i shot.png shot.ppm
mkdir result
cmd /c "target\release\whisper-annotator.exe result < shot.ppm"
```

`whisper-measure` tells how fast and how exactly a speech model writes down
[recordings of your own](docs/microphone-baseline.md). How to compare two models or two programs with it is described
[here](docs/rtx-asr-benchmark.md). Both pages are in Russian.

### Project Structure

Three programs: `whisper-tool` is the application, `whisper-engine` the speech recognition, `whisper-annotator` the image editor.
Only the second one links whisper.cpp and CUDA. A crash in there or in the editor does not take the application with it.

```mermaid
flowchart TD
    app["app: whisper-tool"] --> windows & linux & ui & audio & speech & screen & capture & editor
    engine["engine: whisper-engine"] --> speech
    measure["measure: whisper-measure"] --> app
    annotator["annotator: whisper-annotator"] --> editor
    windows & linux & ui & audio & speech & screen & capture & editor --> os --> core
```

| Folder | Content |
|---|---|
| `crates/core` | settings, voice command grammar, shared types and the interfaces between the parts |
| `crates/os` | windows, bitmaps, child processes, external programs, clock |
| `crates/windows`, `crates/linux` | hotkeys, pasting, clipboard, focus lock, beeps, ending processes |
| `crates/ui` | tray icon, popups, recording indicator |
| `crates/audio` | microphones and recording, with PortAudio |
| `crates/speech` | speech models, language choice, protocol, supervision of the recognition process |
| `crates/engine` | the recognition process |
| `crates/screen` | screenshots and video: steps, files, encoders |
| `crates/capture` | frozen picture, region selection and region capture on Windows |
| `crates/editor` | starts the image editor and reads its result |
| `crates/annotator` | the image editor |
| `crates/app` | dictation, commands, address monitor, start and stop |
| `crates/measure` | measures speed and accuracy of the speech recognition |
| `crates/fixtures` | access to the recorded cases in `tests/fixtures`. Many come from the Python version, from commits that are not published |

## Troubleshooting

- **What happened?** `activity.log` in the output folder has a line for every recording, paste, capture and error. The tray
  menu opens it.
- **The keys do nothing.** The speech model is still being downloaded or loaded, see [Run](#run), or the phrase before is still
  being processed. If that does not end, choose `Restart Whisper`. An unfinished download then begins anew.
- **The keys do nothing in one window.** It runs as administrator: Windows does not pass its keys on to a normal program.
- **The icon is red.** The popup and `logs\` say why. After a mistake in `config.yaml`, correct it and choose `Restart Whisper`.
- **The icon has gone.** The reason is at the end of `logs\whisper.err.log`. After the next start it is in
  `logs\whisper.err.previous.log`.
- **Dictation is slow.** Look for `MODEL_READY` in `activity.log`. If it names `cpu`, the NVIDIA card could not be used; the
  line before says why. Without a card take `small` or `medium` with `int8`.
- **Wrong microphone.** Choose it in the tray menu, or choose `Use config.yaml` there and set a part of its name as
  `input_device`. Check the microphone permission of Windows if none works.
- **Text is copied but not pasted.** On Windows try another `paste_hotkey`; a window that runs as administrator accepts no keys
  from a normal program. On Linux `./run.sh status` says whether `wtype` or `ydotool` is there. Programs made with GTK 3, for
  example Mousepad, and programs that run through XWayland do not understand the keys of `wtype`: press Ctrl+V yourself, or
  remove `wtype` and set up `ydotool`.
- **The editor does not open.** Run `install.ps1` or `./install.sh` again.
- **Linux: "Trigger socket … not found".** The program is not running or is still loading the model, see `./run.sh status`. If
  Hyprland has another `XDG_RUNTIME_DIR`, set `WHISPER_TOOL_SOCKET` for both.

## License

MIT. The programs that `install.ps1` downloads have licences of their own: ffmpeg (GPL) and the CUDA libraries
(NVIDIA, `bin\engine-cuda\libcublas.txt`). So have three parts of this repository:
[PortAudio](crates/audio/vendor/portaudio/LICENSE.txt) (MIT), the [Lucide](crates/annotator/licenses/lucide.txt) icons (ISC)
and the font [Aileron](crates/screen/assets/Aileron-LICENSE.txt) (CC0).
