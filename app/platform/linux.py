"""Linux backend for ``app.platform``.

Targets Wayland (Hyprland) primarily, with X11 fallbacks where they're
free. The compositor is responsible for global hotkeys: it binds
F-keys to ``python main.py --trigger <name>`` which talks to the running
daemon over a Unix socket (see :mod:`app.platform.linux_ipc`).

Other Win32 substitutions:

* ``winsound.Beep``      → ``paplay`` / ``aplay`` / synthesized tone via sounddevice
* ``keybd_event``        → ``ydotool key``
* ``pyperclip``          → ``wl-copy`` / ``wl-paste`` (X11 fallback via ``xclip``)
* PowerShell + taskkill  → ``pkill`` on the resolved name
* Tk overlays            → still Tk *if* tkinter is importable, else degraded
* DPI awareness          → unnecessary; the compositor reports logical px
* Foreground lock        → Hyprland ``misc:focus_on_activate`` / no-op

Imports are deliberately lazy where they touch optional system tools,
so the module loads even on a stripped-down system that's only running,
say, the voice transcription daemon over SSH.
"""

from __future__ import annotations

import logging
import math
import os
import re
import shutil
import subprocess
import sys
import threading
from pathlib import Path
from typing import Callable, Optional


PLATFORM_NAME = "linux"


_log = logging.getLogger(__name__)


# ── Bootstrap ──────────────────────────────────────────────────────────────

def bootstrap() -> None:
    """No-op on Linux — kept for API parity with the Windows backend.

    CUDA loads via the wheel's RPATH; DPI scaling is the compositor's
    problem; ``mss`` reports pixels in the same space the compositor uses.
    """
    return None


# ── Audio cues ─────────────────────────────────────────────────────────────

def _have(cmd: str) -> bool:
    return shutil.which(cmd) is not None


def _synth_beep(pairs) -> bool:
    """Generate sine tones with sounddevice if installed, return ``True`` on success."""
    try:
        import numpy as np
        import sounddevice as sd
    except Exception:
        return False
    sr = 44100
    chunks = []
    for freq, ms in pairs:
        n = int(sr * ms / 1000.0)
        if n <= 0:
            continue
        t = np.arange(n) / sr
        wave = 0.25 * np.sin(2 * math.pi * freq * t).astype("float32")
        # Short attack/release so the click doesn't sound like a glitch.
        fade = min(n // 10, int(sr * 0.01))
        if fade > 0:
            wave[:fade] *= np.linspace(0.0, 1.0, fade, dtype="float32")
            wave[-fade:] *= np.linspace(1.0, 0.0, fade, dtype="float32")
        chunks.append(wave)
    if not chunks:
        return False
    try:
        sd.play(np.concatenate(chunks), samplerate=sr, blocking=True)
        return True
    except Exception:
        return False


def _beep(pairs) -> None:
    """Best-effort beep. Falls back along: sounddevice → paplay → terminal bell."""
    if _synth_beep(pairs):
        return
    # paplay doesn't generate tones; we don't ship sample files, so the
    # only thing left here is the terminal bell.
    sys.stdout.write("\a")
    sys.stdout.flush()


def voice_beep_start() -> None: _beep([(800, 150)])
def voice_beep_stop() -> None: _beep([(400, 150)])
def voice_beep_error() -> None: _beep([(300, 100), (300, 100)])
def sound_video_start() -> None: _beep([(660, 80), (988, 100)])
def sound_video_stop() -> None: _beep([(988, 70), (660, 110)])
def sound_shutter() -> None: _beep([(1500, 40)])


# ── Clipboard ──────────────────────────────────────────────────────────────

def _is_wayland() -> bool:
    return bool(os.environ.get("WAYLAND_DISPLAY"))


def clipboard_copy(text: str) -> None:
    """Push ``text`` onto the system clipboard.

    Prefers ``wl-copy`` under Wayland, then ``xclip``/``xsel`` under X11.
    Falls back to pyperclip if installed, then quietly drops the write.
    """
    if _is_wayland() and _have("wl-copy"):
        subprocess.run(
            ["wl-copy"],
            input=text,
            text=True,
            check=False,
            timeout=2,
        )
        return
    if _have("xclip"):
        subprocess.run(
            ["xclip", "-selection", "clipboard"],
            input=text,
            text=True,
            check=False,
            timeout=2,
        )
        return
    if _have("xsel"):
        subprocess.run(
            ["xsel", "--clipboard", "--input"],
            input=text,
            text=True,
            check=False,
            timeout=2,
        )
        return
    try:
        import pyperclip
        pyperclip.copy(text)
    except Exception as e:
        _log.warning("clipboard_copy: no backend (%s)", e)


def clipboard_copy_image(path) -> None:
    """Push the PNG at ``path`` onto the system clipboard as ``image/png``.

    This exists because the Electron annotator's own ``clipboard.writeImage``
    doesn't survive on Wayland/X11: the annotator calls ``app.exit(0)`` right
    after writing the image, and a Wayland/X11 selection is served by its
    *owning process* — once Electron dies, the clipboard image is gone. So we
    re-publish the saved PNG from a tool that daemonizes and keeps serving it:
    ``wl-copy`` forks a background copy holder, and ``xclip`` stays resident on
    X11. Raises on total failure so the caller can surface a clipboard error.
    """
    data = Path(path).read_bytes()
    if _is_wayland() and _have("wl-copy"):
        subprocess.run(
            ["wl-copy", "--type", "image/png"],
            input=data,
            check=True,
            timeout=5,
        )
        return
    if _have("xclip"):
        subprocess.run(
            ["xclip", "-selection", "clipboard", "-t", "image/png"],
            input=data,
            check=True,
            timeout=5,
        )
        return
    raise RuntimeError(
        "no image-clipboard backend: install wl-copy (Wayland) or xclip (X11)"
    )


def clipboard_paste_text() -> str:
    if _is_wayland() and _have("wl-paste"):
        out = subprocess.run(
            ["wl-paste", "--no-newline"],
            capture_output=True, text=True, check=False, timeout=2,
        )
        return out.stdout
    if _have("xclip"):
        out = subprocess.run(
            ["xclip", "-selection", "clipboard", "-o"],
            capture_output=True, text=True, check=False, timeout=2,
        )
        return out.stdout
    if _have("xsel"):
        out = subprocess.run(
            ["xsel", "--clipboard", "--output"],
            capture_output=True, text=True, check=False, timeout=2,
        )
        return out.stdout
    try:
        import pyperclip
        return pyperclip.paste()
    except Exception:
        return ""


# ── Paste keystroke into active window ─────────────────────────────────────

# Window classes whose paste shortcut is Ctrl+Shift+V (terminals).
# Everything else gets plain Ctrl+V. Add new terminals here as needed.
_TERMINAL_WINDOW_CLASSES = frozenset({
    "kitty",
    "foot",
    "ghostty", "com.mitchellh.ghostty",
    "Alacritty", "alacritty",
    "wezterm", "org.wezfurlong.wezterm",
    "gnome-terminal", "org.gnome.Terminal",
    "konsole", "org.kde.konsole",
    "xterm", "URxvt", "urxvt",
    "terminator", "tilix", "st",
    "io.elementary.terminal",
})


def _focused_window_class() -> str:
    """Best-effort lookup of the active window's class via Hyprland."""
    if not _have("hyprctl"):
        return ""
    try:
        import json
        out = subprocess.run(
            ["hyprctl", "activewindow", "-j"],
            capture_output=True, text=True, timeout=1, check=False,
        )
        return (json.loads(out.stdout or "{}") or {}).get("class", "") or ""
    except Exception:
        return ""


def send_paste_keystroke() -> None:
    """Emit the paste shortcut for the currently focused window.

    Terminals (kitty/foot/ghostty/…) consume plain Ctrl+V for app control,
    not paste — they expect Ctrl+Shift+V. Detect the focused window class
    via hyprctl and pick the right keystroke. Everything else gets Ctrl+V.
    """
    cls = _focused_window_class()
    paste_in_terminal = cls in _TERMINAL_WINDOW_CLASSES
    if _have("wtype"):
        try:
            if paste_in_terminal:
                cmd = ["wtype", "-M", "ctrl", "-M", "shift",
                       "-P", "v", "-p", "v",
                       "-m", "shift", "-m", "ctrl"]
            else:
                cmd = ["wtype", "-M", "ctrl", "-P", "v", "-p", "v", "-m", "ctrl"]
            subprocess.run(cmd, check=False, timeout=2)
            return
        except Exception as e:
            _log.warning("wtype failed: %s", e)
    if _have("ydotool"):
        # 29 = LEFTCTRL, 42 = LEFTSHIFT, 47 = V in Linux input event codes.
        try:
            if paste_in_terminal:
                keys = ["29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
            else:
                keys = ["29:1", "47:1", "47:0", "29:0"]
            subprocess.run(
                ["ydotool", "key", *keys],
                check=False, timeout=2,
                env={**os.environ},
            )
            return
        except Exception as e:
            _log.warning("ydotool failed: %s", e)
    _log.warning(
        "send_paste_keystroke: neither wtype nor ydotool is available; "
        "text was copied to clipboard, paste manually with Ctrl+V."
    )


# ── Process control (voice commands) ───────────────────────────────────────

def kill_processes_matching(target: str) -> tuple[int, list[str]]:
    """Kill every process whose argv[0] basename contains ``target``.

    Matches the Windows backend's ``ProcessName -like '*target*'``
    semantics — substring match against the binary name only, not the
    full command line. This avoids catching shells/wrappers that just
    happened to mention the target string on their argv.

    ``target`` MUST already be sanitized (alphanumerics, ``-`` and ``_``).
    Returns ``(killed_count, killed_names)``.
    """
    out = subprocess.run(
        ["ps", "-e", "-o", "pid=,args="],
        capture_output=True, text=True, check=False, timeout=5,
    )
    target_lower = target.lower()
    my_pid = os.getpid()
    matches: list[tuple[int, str]] = []
    seen: set[int] = set()
    for line in out.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        pid_raw, _, rest = line.partition(" ")
        try:
            pid = int(pid_raw)
        except ValueError:
            continue
        if pid in seen or pid == my_pid:
            continue
        argv = rest.split()
        if not argv:
            continue
        # Strip a leading interpreter pair like ``python /path/to/app.py``
        # so commands targeting an app by script name still resolve.
        if argv[0].endswith(("/python", "/python3", "python", "python3")) and len(argv) > 1:
            binary_path = argv[1]
        else:
            binary_path = argv[0]
        binary = Path(binary_path).name.lower()
        if not binary or target_lower not in binary:
            continue
        seen.add(pid)
        matches.append((pid, binary))

    names: list[str] = []
    for pid, name in matches:
        kill = subprocess.run(
            ["kill", "-9", str(pid)],
            capture_output=True, text=True, check=False, timeout=5,
        )
        if kill.returncode == 0:
            names.append(name)
    return len(names), names


# ── Hotkey backend ─────────────────────────────────────────────────────────

def make_hotkey_manager(log=None):
    """Return a HotkeyManager that listens for compositor triggers over IPC."""
    from app.platform.linux_ipc import IpcHotkeyManager
    return IpcHotkeyManager(log=log)


# ── Focus-lock backend ─────────────────────────────────────────────────────

# Hyprland equivalent of Windows ``SPI_SETFOREGROUNDLOCKTIMEOUT``: when
# ``misc:focus_on_activate`` is ``false`` and ``misc:disable_autoreload``
# stays untouched, ``hyprctl activatewindow`` requests turn into a
# subtle border highlight instead of a focus steal. We toggle just
# ``focus_on_activate`` because it covers the same real-world cases as
# the Windows lock (Revit, Teams popups) without breaking workflow.

_focus_state: dict[str, object] = {"locked": False, "prev_value": None}
_focus_lock = threading.Lock()


def _hyprctl_get(option: str) -> Optional[str]:
    if not _have("hyprctl"):
        return None
    try:
        out = subprocess.run(
            ["hyprctl", "getoption", option, "-j"],
            capture_output=True, text=True, check=False, timeout=2,
        )
        if out.returncode != 0:
            return None
        import json
        data = json.loads(out.stdout or "{}")
        # `set` is the parsed value; `str` is its string form. Either works.
        value = data.get("int")
        if value is None:
            value = data.get("str")
        return str(value) if value is not None else None
    except Exception as e:
        _log.warning("hyprctl getoption %s failed: %s", option, e)
        return None


def _hyprctl_set(option: str, value: str) -> bool:
    if not _have("hyprctl"):
        return False
    try:
        out = subprocess.run(
            ["hyprctl", "keyword", option, value],
            capture_output=True, text=True, check=False, timeout=2,
        )
        return out.returncode == 0
    except Exception as e:
        _log.warning("hyprctl keyword %s %s failed: %s", option, value, e)
        return False


def focus_lock_is_locked() -> bool:
    with _focus_lock:
        return bool(_focus_state["locked"])


def focus_lock_ensure_locked():
    """``(before, after, adopted)`` — same shape as the Windows backend."""
    with _focus_lock:
        if _focus_state["locked"]:
            return (-1, 0, False)
        prev = _hyprctl_get("misc:focus_on_activate")
        if prev is None:
            # No hyprctl available — pretend we locked so the user sees
            # consistent UI; the lock is just a no-op on this host.
            _focus_state["locked"] = True
            _focus_state["prev_value"] = None
            return (-1, 0, False)
        if prev in ("0", "false"):
            _focus_state["locked"] = True
            _focus_state["prev_value"] = "1"
            return (0, 0, True)
        _hyprctl_set("misc:focus_on_activate", "false")
        _focus_state["locked"] = True
        _focus_state["prev_value"] = prev
        return (1, 0, False)


def _focus_lock_disable():
    prev = _focus_state.get("prev_value")
    if prev is None:
        return
    target = "true" if str(prev) in ("1", "true") else "false"
    _hyprctl_set("misc:focus_on_activate", target)


def focus_lock_toggle():
    """``(new_state_locked, before, after)`` — same shape as Windows backend."""
    with _focus_lock:
        if _focus_state["locked"]:
            _focus_lock_disable()
            _focus_state["locked"] = False
            _focus_state["prev_value"] = None
            return (False, 0, 1)
    before, after, adopted = focus_lock_ensure_locked()
    return (True, before, after)


def focus_lock_restore_if_locked() -> None:
    with _focus_lock:
        if not _focus_state["locked"]:
            return
        _focus_lock_disable()
        _focus_state["locked"] = False
        _focus_state["prev_value"] = None


# ── Screen subsystem ───────────────────────────────────────────────────────

def make_tk_root():
    """Return a Tk root, or ``None`` if Tk is unavailable on this system.

    The screen controller pumps Tk events only when this is non-None.
    Selector and border indicator fall back to native compositor tools
    (``slurp``, ``hyprctl``) when Tk is unavailable.
    """
    try:
        import tkinter as tk
    except Exception:
        _log.info("tkinter unavailable, falling back to slurp/grim overlays")
        return None
    try:
        root = tk.Tk()
        root.withdraw()
        return root
    except Exception as e:
        _log.warning("tkinter import succeeded but Tk() failed: %s", e)
        return None


def capture_primary_screen():
    """Snapshot the primary monitor — same signature as the Tk/mss path.

    Returns ``(rgb_ndarray, monitor_dict)``. Uses ``mss`` when it works;
    on Wayland-only setups where mss can't read the framebuffer we fall
    back to ``grim`` writing to a temp PNG.
    """
    try:
        import numpy as np
        import mss
        with mss.mss() as sct:
            mon = sct.monitors[1]
            raw = sct.grab(mon)
        rgb = np.array(raw)[:, :, :3][:, :, ::-1]
        return rgb, dict(mon)
    except Exception as mss_err:
        _log.info("mss failed (%s); falling back to grim", mss_err)

    if not _have("grim"):
        raise RuntimeError(
            "Screen capture failed: mss returned no frames and `grim` is "
            "not installed. Install grim or fix mss/X11 access."
        )
    import tempfile
    import numpy as np
    from PIL import Image
    with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as f:
        tmp = f.name
    try:
        subprocess.run(["grim", tmp], check=True, timeout=10)
        img = Image.open(tmp).convert("RGB")
        rgb = np.array(img)
    finally:
        try:
            os.unlink(tmp)
        except OSError:
            pass
    h, w = rgb.shape[:2]
    return rgb, {"left": 0, "top": 0, "width": w, "height": h}


def _select_region_slurp():
    """Return ``(x, y, w, h)`` from ``slurp``, or ``None`` if cancelled."""
    if not _have("slurp"):
        return None
    out = subprocess.run(
        ["slurp", "-f", "%x %y %w %h"],
        capture_output=True, text=True, check=False, timeout=120,
    )
    if out.returncode != 0:
        return None
    parts = out.stdout.strip().split()
    if len(parts) != 4:
        return None
    try:
        x, y, w, h = (int(v) for v in parts)
    except ValueError:
        return None
    if w < 5 or h < 5:
        return None
    return (x, y, w, h)


def select_region(root, frozen_image=None, monitor=None):
    """Two-point region selection.

    Prefers the Tk overlay (same UX as Windows). If Tk isn't available,
    falls back to ``slurp`` — slurp ignores the frozen image, which is
    fine because the compositor itself keeps transient UI on screen
    while slurp is grabbing input.
    """
    if root is not None:
        from app.screen.selector import select_region as _tk_select_region
        return _tk_select_region(root, frozen_image=frozen_image, monitor=monitor)
    return _select_region_slurp()


def grab_region():
    """Wayland-native region capture: ``slurp`` picks, ``grim`` captures.

    Returns an RGB ndarray of *exactly* the selected region (real pixels,
    correct per-monitor scale), or ``None`` if the user cancelled.

    This is the right path on Wayland/Hyprland, where the mss frozen-snapshot
    approach breaks two ways: mss reads through XWayland and hands back an
    all-black framebuffer, and slurp's logical multi-monitor coordinates don't
    line up with mss's per-monitor pixel space (so cropping a HiDPI or
    secondary-monitor selection yields an empty region). slurp emits geometry
    in grim's own ``x,y wxh`` format, so grim grabs precisely that area.
    """
    if not (_have("slurp") and _have("grim")):
        return None
    sel = subprocess.run(
        ["slurp", "-f", "%x,%y %wx%h"],
        capture_output=True, text=True, check=False, timeout=120,
    )
    if sel.returncode != 0:
        return None  # cancelled (Esc / right-click)
    geom = sel.stdout.strip()
    if not geom:
        return None
    shot = subprocess.run(
        ["grim", "-g", geom, "-"],
        capture_output=True, check=False, timeout=10,
    )
    if shot.returncode != 0 or not shot.stdout:
        err = shot.stderr.decode("utf-8", "replace").strip()
        raise RuntimeError(f"grim failed for region {geom!r}: {err}")
    import io
    import numpy as np
    from PIL import Image
    img = Image.open(io.BytesIO(shot.stdout)).convert("RGB")
    return np.array(img)


def make_video_recorder(region, fps: int):
    """Video recorder. Reuses the cross-platform mss-based recorder."""
    from app.screen.video import VideoRecorder
    return VideoRecorder(region, fps=fps)


def make_border_indicator(root, region):
    """Four-strip border around the recording region.

    Tk path matches the Windows behaviour. When Tk isn't available we
    return a no-op stub — the recording still happens, just without
    the visible border ring.
    """
    if root is not None:
        from app.screen.video import BorderIndicator
        return BorderIndicator(root, region)
    return _NullBorderIndicator()


class _NullBorderIndicator:
    def show(self) -> None: pass
    def hide(self) -> None: pass


# ── Notifier backend ───────────────────────────────────────────────────────

def make_notifier():
    """Notifier that prefers the existing Tk overlay, falls back to libnotify."""
    try:
        import tkinter  # noqa: F401
        from app.notifier import CommandNotifier
        return CommandNotifier()
    except Exception:
        return _NotifySendNotifier()


class _NotifySendNotifier:
    """libnotify-based replacement when Tk isn't available.

    Same contract as ``app.notifier.CommandNotifier``: start/stop, plus
    show_event / show_command_result.
    """

    def __init__(self) -> None:
        self._available = _have("notify-send")

    def start(self) -> None: pass
    def stop(self) -> None: pass

    def show_event(
        self,
        title: str,
        message: str,
        ok: bool,
        subject_label: Optional[str] = None,
        subject: Optional[str] = None,
        detail: Optional[str] = None,
        ttl_ms: Optional[int] = None,
    ) -> None:
        if not self._available:
            return
        body_lines = []
        if subject:
            body_lines.append(
                f"{subject_label}: {subject}" if subject_label else subject
            )
        if detail:
            body_lines.append(detail)
        body_lines.append(message)
        body = "\n".join(body_lines)
        # Always normal urgency: most Wayland notification daemons (swaync,
        # mako, dunst) make `critical` notifications persistent, ignoring -t.
        urgency = "normal"
        ttl = ttl_ms if ttl_ms else 2000
        try:
            subprocess.run(
                [
                    "notify-send",
                    "-a", "Whisper Screen Tools",
                    "-u", urgency,
                    "-t", str(int(ttl)),
                    title,
                    body,
                ],
                check=False, timeout=2,
            )
        except Exception as e:
            _log.warning("notify-send failed: %s", e)

    def show_command_result(
        self,
        spoken_text: str,
        command_id: Optional[str],
        message: str,
        ok: bool,
    ) -> None:
        title = "Command Completed" if ok else "Command Failed"
        detail = f"Heard: {spoken_text}" if spoken_text else None
        self.show_event(
            title=title,
            message=message,
            ok=ok,
            subject_label="Command",
            subject=command_id or "unrecognized-command",
            detail=detail,
        )
