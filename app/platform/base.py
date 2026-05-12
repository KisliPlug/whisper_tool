"""Cross-platform contract every backend in ``app.platform`` must honour.

This file is the *only* place where the shared signatures live. Backends
import these protocols/dataclasses, implement the matching callables,
then re-export them by the same name. Drift between backends shows up
here first, which is easier to spot than at the call sites.

Nothing in this module touches the OS — it's pure typing and small
dataclasses. Importing it on any platform must succeed.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Callable, Optional, Protocol, Tuple


# ── Hotkey backend ─────────────────────────────────────────────────────────

class HotkeyManagerLike(Protocol):
    """Both backends expose an object with this surface.

    The Windows backend keeps the legacy ``GetAsyncKeyState`` poller.
    The Linux backend runs a Unix-socket IPC server that the
    compositor (Hyprland) pokes via short-lived CLI invocations.
    """

    def add_hold(
        self,
        hotkey: str,
        on_press: Callable[[], None],
        on_release: Callable[[], None],
    ) -> None: ...

    def add_toggle(self, hotkey: str, on_tap: Callable[[], None]) -> None: ...

    def set_tick(self, fn: Callable[[], None]) -> None: ...

    def start(self) -> None: ...
    def stop(self) -> None: ...
    def wait(self) -> None: ...


# ── Focus-lock backend ─────────────────────────────────────────────────────

# Both backends report tuples in the same shape as the original Windows
# module returned, so logging strings keep working unchanged.
FocusLockState = Tuple[int, int]               # (before_ms, after_ms)
FocusLockEnsureState = Tuple[int, int, bool]    # (before_ms, after_ms, adopted)
FocusLockToggleState = Tuple[bool, int, int]    # (new_locked, before_ms, after_ms)


# ── Notifier backend ───────────────────────────────────────────────────────

class NotifierLike(Protocol):
    """Same contract as the original ``app.notifier.CommandNotifier``."""

    def start(self) -> None: ...
    def stop(self) -> None: ...

    def show_event(
        self,
        title: str,
        message: str,
        ok: bool,
        subject_label: Optional[str] = None,
        subject: Optional[str] = None,
        detail: Optional[str] = None,
        ttl_ms: Optional[int] = None,
    ) -> None: ...

    def show_command_result(
        self,
        spoken_text: str,
        command_id: Optional[str],
        message: str,
        ok: bool,
    ) -> None: ...


# ── Screen subsystem ───────────────────────────────────────────────────────

@dataclass
class MonitorRect:
    """Rectangle of the primary monitor in absolute screen pixels."""

    left: int
    top: int
    width: int
    height: int

    def as_mss_dict(self) -> dict:
        return {
            "left": self.left,
            "top": self.top,
            "width": self.width,
            "height": self.height,
        }


Region = Tuple[int, int, int, int]  # (x, y, w, h) in absolute screen pixels


class VideoRecorderLike(Protocol):
    """Same contract as ``app.screen.video.VideoRecorder``."""

    def start(self) -> None: ...
    def stop(self) -> Tuple[list, int]: ...  # (frames, fps)


class BorderIndicatorLike(Protocol):
    """Same contract as ``app.screen.video.BorderIndicator``."""

    def show(self) -> None: ...
    def hide(self) -> None: ...


# ── Misc ───────────────────────────────────────────────────────────────────

# A Tk root or None — Linux backend may return ``None`` when Tk is
# unavailable; controller code must tolerate ``None`` and skip Tk pumping.
TkRoot = Any
