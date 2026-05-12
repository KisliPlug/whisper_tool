"""Prevent other apps from stealing the foreground window.

The real implementation lives in :mod:`app.platform`:

* Windows  — cranks ``SPI_SETFOREGROUNDLOCKTIMEOUT`` to a huge value via
  Win32, so ``SetForegroundWindow`` calls from other apps get
  downgraded to a taskbar flash. The setting is process-wide-global,
  so we always snapshot the previous value on lock and restore it on
  unlock. ``restore_if_locked()`` is meant for the App shutdown path —
  if Whisper crashes while locked, on next run it'll still be locked
  until you tap the toggle again or call ``restore_if_locked()`` once.
* Linux/Hyprland — toggles ``misc:focus_on_activate`` via ``hyprctl``,
  which is the closest analogue (``activatewindow`` requests turn into
  a subtle border highlight instead of a focus steal).

This module is a thin re-export so existing callers (``main.py``) keep
working unchanged.
"""

from __future__ import annotations

from app import platform


def is_locked() -> bool:
    return platform.focus_lock_is_locked()


def ensure_locked():
    return platform.focus_lock_ensure_locked()


def toggle():
    return platform.focus_lock_toggle()


def restore_if_locked() -> None:
    platform.focus_lock_restore_if_locked()
