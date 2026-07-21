"""Windows backend for ``app.platform``.

Mostly thin wrappers around the existing platform-specific modules
(``app.focus_lock``, ``app.hotkey``, ``app.inserter``, ``app.notifier``,
``app.screen.*``). They predate the platform abstraction and stay
authoritative for Windows behaviour — this file just re-shapes their
APIs to match the cross-platform surface in ``base.py``.
"""

from __future__ import annotations

import os
import sys
from typing import Callable, Optional

import pyperclip


PLATFORM_NAME = "windows"


# ── Bootstrap ──────────────────────────────────────────────────────────────

def bootstrap() -> None:
    """Run once at process start, before importing heavy modules."""
    # CUDA library paths shipped via pip wheels.
    try:
        import nvidia.cublas
        import nvidia.cudnn
        for pkg in (nvidia.cublas, nvidia.cudnn):
            dll_dir = os.path.join(pkg.__path__[0], "bin")
            if os.path.isdir(dll_dir):
                try:
                    os.add_dll_directory(dll_dir)
                except (AttributeError, OSError):
                    pass
                os.environ["PATH"] = (
                    dll_dir + os.pathsep + os.environ.get("PATH", "")
                )
    except ImportError:
        pass

    # Per-monitor DPI awareness so Tk reports physical pixel coords
    # that match mss.grab().
    try:
        import ctypes
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass


# ── Audio cues ─────────────────────────────────────────────────────────────

def _beep(pairs):
    try:
        import winsound
        for freq, ms in pairs:
            winsound.Beep(freq, ms)
    except Exception:
        pass


def voice_beep_start() -> None: _beep([(800, 150)])
def voice_beep_stop() -> None: _beep([(400, 150)])
def voice_beep_error() -> None: _beep([(300, 100), (300, 100)])
def sound_video_start() -> None: _beep([(660, 80), (988, 100)])
def sound_video_stop() -> None: _beep([(988, 70), (660, 110)])
def sound_shutter() -> None: _beep([(1500, 40)])


# ── Clipboard ──────────────────────────────────────────────────────────────

def clipboard_copy(text: str) -> None:
    pyperclip.copy(text)


def clipboard_paste_text() -> str:
    return pyperclip.paste()


def clipboard_copy_image(path) -> None:
    """No-op: the Electron annotator already owns the image clipboard here.

    Unlike Wayland/X11, the Win32 clipboard copies the image data into the
    OS at ``clipboard.writeImage`` time, so it survives the annotator exiting.
    Kept for API parity with the Linux backend, which must re-publish the PNG.
    """
    return None


# ── Paste keystroke into active window ─────────────────────────────────────

def send_paste_keystroke() -> None:
    """Shift+Insert via keybd_event — sends to current foreground window.

    Shift+Insert is more universal than Ctrl+V (terminals intercept Ctrl+V).
    """
    import ctypes
    user32 = ctypes.windll.user32
    VK_SHIFT = 0x10
    VK_INSERT = 0x2D
    KEYEVENTF_KEYUP = 0x0002
    user32.keybd_event(VK_SHIFT, 0, 0, 0)
    user32.keybd_event(VK_INSERT, 0, 0, 0)
    user32.keybd_event(VK_INSERT, 0, KEYEVENTF_KEYUP, 0)
    user32.keybd_event(VK_SHIFT, 0, KEYEVENTF_KEYUP, 0)


# ── Process control (voice commands) ───────────────────────────────────────

def kill_processes_matching(target: str) -> tuple[int, list[str]]:
    """Kill every process whose image-name contains ``target`` (case-insensitive).

    ``target`` MUST already be sanitized.
    Returns ``(killed_count, killed_names)``.
    """
    import subprocess
    ps_cmd = (
        "Get-Process | "
        f"Where-Object {{ $_.ProcessName -like '*{target}*' }} | "
        r"ForEach-Object { '{0}|{1}' -f $_.Id, $_.ProcessName }"
    )
    result = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-Command", ps_cmd],
        capture_output=True, text=True, timeout=10,
    )
    matches = []
    seen = set()
    for line in result.stdout.splitlines():
        line = line.strip()
        if not line or "|" not in line:
            continue
        pid_raw, name = line.split("|", 1)
        try:
            pid = int(pid_raw)
        except ValueError:
            continue
        if pid in seen:
            continue
        seen.add(pid)
        matches.append((pid, name.strip()))

    names = []
    for pid, name in matches:
        kill = subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(pid)],
            capture_output=True, text=True, timeout=10,
        )
        output = f"{kill.stdout}\n{kill.stderr}"
        if kill.returncode == 0 or "SUCCESS:" in output:
            names.append(name)
    return len(names), names


# ── Hotkey backend ─────────────────────────────────────────────────────────

def make_hotkey_manager(log=None):
    """Return a HotkeyManager bound to the Windows polling implementation."""
    from app.hotkey import HotkeyManager
    return HotkeyManager(log=log)


# ── Focus-lock backend ─────────────────────────────────────────────────────

def focus_lock_is_locked() -> bool:
    from . import _focus_lock_win
    return _focus_lock_win.is_locked()


def focus_lock_ensure_locked():
    from . import _focus_lock_win
    return _focus_lock_win.ensure_locked()


def focus_lock_toggle():
    from . import _focus_lock_win
    return _focus_lock_win.toggle()


def focus_lock_restore_if_locked() -> None:
    from . import _focus_lock_win
    _focus_lock_win.restore_if_locked()


# ── Screen subsystem ───────────────────────────────────────────────────────

def make_tk_root():
    import tkinter as tk
    root = tk.Tk()
    root.withdraw()
    return root


def capture_primary_screen():
    from app.screen.selector import capture_primary_screen as _cps
    return _cps()


def select_region(root, frozen_image=None, monitor=None):
    from app.screen.selector import select_region as _sr
    return _sr(root, frozen_image=frozen_image, monitor=monitor)


def make_video_recorder(region, fps: int):
    from app.screen.video import VideoRecorder
    return VideoRecorder(region, fps=fps)


def make_border_indicator(root, region):
    from app.screen.video import BorderIndicator
    return BorderIndicator(root, region)


# ── Notifier backend ───────────────────────────────────────────────────────

def make_notifier():
    from app.notifier import CommandNotifier
    return CommandNotifier()
