"""Platform abstraction layer.

The rest of the app imports ``app.platform`` and treats it as a flat
namespace of functions/classes; this module hides which OS we're on.

The package picks the implementation at import time:

* ``sys.platform == "win32"`` → ``app.platform.windows``
* anything else                 → ``app.platform.linux``

Each backend re-exports the same public symbols (see ``base.py``), so
calling code never branches on platform itself. New platforms slot in
by adding another backend module and a branch below.
"""

from __future__ import annotations

import sys

if sys.platform == "win32":
    from . import windows as _backend
else:
    from . import linux as _backend


# Re-export the full backend API. Everything listed here is part of the
# stable cross-platform surface; new symbols go in ``base.py`` first so
# both backends stay in lockstep.
PLATFORM_NAME = _backend.PLATFORM_NAME

# Audio cues
voice_beep_start = _backend.voice_beep_start
voice_beep_stop = _backend.voice_beep_stop
voice_beep_error = _backend.voice_beep_error
sound_video_start = _backend.sound_video_start
sound_video_stop = _backend.sound_video_stop
sound_shutter = _backend.sound_shutter

# Clipboard
clipboard_copy = _backend.clipboard_copy
clipboard_paste_text = _backend.clipboard_paste_text
clipboard_copy_image = _backend.clipboard_copy_image

# Paste-into-active-window
send_paste_keystroke = _backend.send_paste_keystroke

# Process control (voice commands)
kill_processes_matching = _backend.kill_processes_matching

# Hotkey backend factory (subclass of HotkeyManager-compatible class)
make_hotkey_manager = _backend.make_hotkey_manager

# Focus-lock backend
focus_lock_is_locked = _backend.focus_lock_is_locked
focus_lock_ensure_locked = _backend.focus_lock_ensure_locked
focus_lock_toggle = _backend.focus_lock_toggle
focus_lock_restore_if_locked = _backend.focus_lock_restore_if_locked

# Region selector + screen capture
capture_primary_screen = _backend.capture_primary_screen
select_region = _backend.select_region
# One-shot Wayland-native region grab (slurp+grim). Only the Linux backend
# provides it; ``None`` elsewhere so callers can fall back to the legacy
# capture → select → crop path.
grab_region = getattr(_backend, "grab_region", None)
make_video_recorder = _backend.make_video_recorder
make_border_indicator = _backend.make_border_indicator
make_tk_root = _backend.make_tk_root

# Notifier backend
make_notifier = _backend.make_notifier

# Bootstrap (DPI awareness, CUDA DLL paths, etc.) — runs once at startup.
bootstrap = _backend.bootstrap


__all__ = [
    "PLATFORM_NAME",
    "voice_beep_start",
    "voice_beep_stop",
    "voice_beep_error",
    "sound_video_start",
    "sound_video_stop",
    "sound_shutter",
    "clipboard_copy",
    "clipboard_paste_text",
    "clipboard_copy_image",
    "send_paste_keystroke",
    "kill_processes_matching",
    "make_hotkey_manager",
    "focus_lock_is_locked",
    "focus_lock_ensure_locked",
    "focus_lock_toggle",
    "focus_lock_restore_if_locked",
    "capture_primary_screen",
    "select_region",
    "grab_region",
    "make_video_recorder",
    "make_border_indicator",
    "make_tk_root",
    "make_notifier",
    "bootstrap",
]
