"""Runtime microphone override shared with the tray supervisor.

The tray runs in its own process and cannot call into the app, so a
manual microphone pick is handed over as a one-line sentinel file --
the same idiom as the shutdown sentinel. The app polls it on its hotkey
tick, so switching takes effect without a restart and survives one.

File contents: a device name substring, a numeric index, or ``default``
to follow the system default. An absent or empty file means "no
override" -- the app falls back to ``input_device`` from config.yaml.
"""

from __future__ import annotations

import logging
import os
import sys
import time
from dataclasses import dataclass
from pathlib import Path


ENV_PATH = "WHISPER_INPUT_DEVICE_FILE"
_DIR_NAME = "WhisperScreenTools"
_FILE_NAME = "whisper.input_device"

# The hotkey loop ticks at ~100 Hz; the override changes at human speed.
_MIN_POLL_INTERVAL_S = 1.0


@dataclass(frozen=True)
class InputChange:
    """Override state after a change.

    ``override`` is the raw selector text, or None when the file is gone
    and the configured microphone applies again.
    """

    override: str | None


def default_override_path() -> Path:
    """Where the tray and the app agree to exchange the override."""
    env_path = os.environ.get(ENV_PATH)
    if env_path:
        return Path(env_path)
    if sys.platform == "win32":
        root = os.environ.get("LOCALAPPDATA") or str(Path.home())
        return Path(root) / _DIR_NAME / _FILE_NAME
    state = os.environ.get("XDG_STATE_HOME") or str(Path.home() / ".local" / "state")
    return Path(state) / "whisper-screen-tools" / _FILE_NAME


class InputDeviceOverride:
    """Reads the override file and reports each change exactly once."""

    def __init__(
        self,
        path: str | Path | None = None,
        log: logging.Logger | None = None,
        min_interval_s: float = _MIN_POLL_INTERVAL_S,
    ) -> None:
        self._path = Path(path) if path is not None else default_override_path()
        self._log = log
        self._min_interval_s = max(0.0, float(min_interval_s))
        self._signature: tuple[int, int] | None = None
        self._seen = False
        self._next_poll_at = 0.0

    @property
    def path(self) -> Path:
        return self._path

    def read(self) -> str | None:
        """Current selector text, or None when no override is set."""
        try:
            text = self._path.read_text(encoding="utf-8-sig")
        except FileNotFoundError:
            return None
        except OSError as e:
            if self._log is not None:
                self._log.warning("AUDIO_WARN   | override read failed: %s", e)
            return None
        for line in text.splitlines():
            selector = line.strip()
            if selector:
                return selector
        return None

    def poll(self) -> InputChange | None:
        """Report the override if it changed since the last poll.

        Stateful cursor: returns None while nothing changed, so the caller
        can call it on every tick. Throttled internally to keep the hotkey
        loop off the filesystem.
        """
        now = time.monotonic()
        if self._seen and now < self._next_poll_at:
            return None
        self._next_poll_at = now + self._min_interval_s

        signature = self._signature_now()
        if self._seen and signature == self._signature:
            return None
        self._signature = signature
        self._seen = True
        return InputChange(override=self.read())

    def _signature_now(self) -> tuple[int, int] | None:
        try:
            stat = self._path.stat()
        except OSError:
            return None
        return (stat.st_mtime_ns, stat.st_size)
