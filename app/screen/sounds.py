"""Short audio feedback for screen capture events.

The actual sound implementation lives in :mod:`app.platform` (winsound
on Windows, synthesized tones via sounddevice on Linux). This module
keeps its old function names so call sites elsewhere don't change.
"""

from __future__ import annotations

from app import platform


def video_start() -> None:
    platform.sound_video_start()


def video_stop() -> None:
    platform.sound_video_stop()


def shutter() -> None:
    platform.sound_shutter()
