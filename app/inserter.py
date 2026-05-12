"""Text inserter — pastes text into the active application.

Cross-platform shim: the actual keystroke and clipboard plumbing lives
in :mod:`app.platform`. On Windows that's ``keybd_event(Shift+Insert)``
plus pyperclip; on Linux it's ``ydotool key`` plus ``wl-copy``.

Shift+Insert is more universal than Ctrl+V (terminal TUIs intercept
Ctrl+V), so both backends settle on it.
"""

from __future__ import annotations

import time
from queue import Queue, Empty

from app import platform


class TextInserter:
    """Inserts text into the target window via clipboard + paste keystroke.

    Background threads enqueue text via paste(). The main hotkey poll
    drains the queue on its tick callback, so the keystroke runs from
    a single thread (matters on Windows where keybd_event needs the
    foreground window to be the user's target window).
    """

    def __init__(self, mode: str = "clipboard", char_delay: float = 0.005) -> None:
        self.mode = mode
        self.char_delay = char_delay
        self._queue: Queue[str] = Queue()

    def capture_target_window(self) -> None:
        """No-op — the platform paste keystroke targets the active window."""
        pass

    def paste(self, text: str) -> bool:
        """Enqueue text for pasting (called from any thread)."""
        if not text:
            return False
        self._queue.put(text)
        return True

    def copy_to_clipboard(self, text: str) -> None:
        """Just copy text to clipboard without pasting (for the final full text)."""
        if text:
            platform.clipboard_copy(text)

    def poll_and_paste(self) -> None:
        """Paste ONE pending item. Called from the hotkey thread tick."""
        try:
            text = self._queue.get_nowait()
        except Empty:
            return

        try:
            platform.clipboard_copy(text)
            time.sleep(0.02)
            platform.send_paste_keystroke()
            time.sleep(0.05)
        except Exception as e:
            print(f"Paste error: {e}")

    def shutdown(self) -> None:
        """No-op — no subprocess to terminate."""
        pass
