from __future__ import annotations

import ctypes
import math
import queue
import sys
import threading
import tkinter as tk
from collections import deque
from dataclasses import dataclass
from typing import Callable


_GWL_EXSTYLE = -20
_WS_EX_NOACTIVATE = 0x08000000
_WS_EX_TOOLWINDOW = 0x00000080
_GA_ROOT = 2
_SW_SHOWNA = 8
_HWND_TOPMOST = -1
_SWP_NOACTIVATE = 0x0010
_SWP_SHOWWINDOW = 0x0040


def _toplevel_hwnd(window: tk.Toplevel) -> int:
    """Return the actual Win32 HWND of a Tk Toplevel.

    Tk's `winfo_id()` returns the inner content HWND; walking to the
    GA_ROOT ancestor gets the top-level frame that owns the window
    style bits we want to flip.
    """
    user32 = ctypes.windll.user32
    inner = window.winfo_id()
    root = user32.GetAncestor(inner, _GA_ROOT)
    return int(root) if root else int(inner)


def _stamp_noactivate(window: tk.Toplevel) -> None:
    """Set WS_EX_NOACTIVATE on a withdrawn Tk Toplevel."""
    if sys.platform != "win32":
        return
    try:
        hwnd = _toplevel_hwnd(window)
        user32 = ctypes.windll.user32
        ex = user32.GetWindowLongW(hwnd, _GWL_EXSTYLE)
        user32.SetWindowLongW(
            hwnd, _GWL_EXSTYLE, ex | _WS_EX_NOACTIVATE | _WS_EX_TOOLWINDOW,
        )
    except Exception:
        pass


def _show_noactivate_at(
    window: tk.Toplevel, x: int, y: int, w: int, h: int,
) -> None:
    """Show a withdrawn Tk popup at (x,y,w,h) without giving it focus.

    Why: Tk's `deiconify()` calls ShowWindow(SW_SHOWNORMAL) which
    activates the window even with WS_EX_NOACTIVATE set, stealing
    foreground from the user's target window and breaking automatic
    paste. Tk's `geometry()` on a withdrawn window also doesn't
    actually call SetWindowPos, so SW_SHOWNA alone would show the
    popup at the default top-left.

    Path: SetWindowPos with SWP_NOACTIVATE + SWP_SHOWWINDOW positions
    AND shows the window in one call, without activating. Caller must
    have already stamped WS_EX_NOACTIVATE via `_stamp_noactivate`.
    """
    if sys.platform != "win32":
        try:
            window.geometry(f"{w}x{h}+{x}+{y}")
            window.deiconify()
        except Exception:
            pass
        return
    try:
        hwnd = _toplevel_hwnd(window)
        user32 = ctypes.windll.user32
        # HWND_TOPMOST = (HWND)-1; pass via c_void_p so the value is
        # sign-extended correctly to pointer size on 64-bit Windows.
        user32.SetWindowPos(
            ctypes.c_void_p(hwnd),
            ctypes.c_void_p(_HWND_TOPMOST),
            x, y, w, h,
            _SWP_NOACTIVATE | _SWP_SHOWWINDOW,
        )
    except Exception:
        try:
            window.geometry(f"{w}x{h}+{x}+{y}")
            window.deiconify()
        except Exception:
            pass


@dataclass(frozen=True)
class NotificationPalette:
    border: str
    accent: str
    title_fg: str
    text_fg: str = "#111827"
    muted_fg: str = "#4b5563"


STATUS_PALETTES: dict[str, NotificationPalette] = {
    "done": NotificationPalette("#16a34a", "#dcfce7", "#15803d"),
    "failed": NotificationPalette("#dc2626", "#fee2e2", "#991b1b"),
}


RECORDING_PALETTES: dict[str, NotificationPalette] = {
    # Green for voice recording — red is reserved for failure/error popups.
    "voice": NotificationPalette("#16a34a", "#f0fdf4", "#15803d"),
    "command": NotificationPalette("#9333ea", "#faf5ff", "#6b21a8"),
}


RECORDING_LABELS: dict[str, str] = {
    "voice": "● Recording voice",
    "command": "● Recording command",
}


class CommandNotifier:
    def __init__(
        self,
        default_popup_duration_ms: int = 4200,
    ) -> None:
        self._events: queue.Queue = queue.Queue()
        self._worker: threading.Thread | None = None
        self._running = False
        self._root: tk.Tk | None = None
        self._popup_window: tk.Toplevel | None = None
        self._popup_close_after_id = None
        self._default_popup_duration_ms = max(1000, int(default_popup_duration_ms))
        # Recording indicator state (mutated only on the Tk worker thread).
        self._rec_window: tk.Toplevel | None = None
        self._rec_canvas: tk.Canvas | None = None
        self._rec_palette: NotificationPalette | None = None
        self._rec_level_provider: Callable[[], float] | None = None
        self._rec_after_id = None
        self._rec_levels: deque[float] = deque(maxlen=60)

    def start(self) -> None:
        if self._running:
            return
        self._running = True
        self._worker = threading.Thread(target=self._run, daemon=True)
        self._worker.start()

    def stop(self) -> None:
        if not self._running:
            return
        self._running = False
        self._events.put(("__shutdown__",))
        if self._worker is not None:
            self._worker.join(timeout=5.0)

    def set_default_popup_duration(self, ttl_ms: int) -> None:
        self._default_popup_duration_ms = max(1000, int(ttl_ms))

    def show_command_result(
        self,
        spoken_text: str,
        command_id: str | None,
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

    def show_event(
        self,
        title: str,
        message: str,
        ok: bool,
        subject_label: str | None = None,
        subject: str | None = None,
        detail: str | None = None,
        ttl_ms: int | None = None,
    ) -> None:
        self._events.put(
            ("show", title, message, ok, subject_label, subject, detail, ttl_ms)
        )

    def show_recording(
        self,
        mode: str,
        level_provider: Callable[[], float],
        device_label: str | None = None,
    ) -> None:
        """Show a live recording indicator (animated waveform bars).

        `mode` selects palette/label: "voice" or "command".
        `level_provider` is polled on the Tk thread to drive the animation.
        `device_label` names the live microphone under the title.
        """
        self._events.put(("show_rec", mode, level_provider, device_label))

    def hide_recording(self) -> None:
        self._events.put(("hide_rec",))

    def _run(self) -> None:
        self._root = tk.Tk()
        self._root.withdraw()
        try:
            while self._running:
                try:
                    # Short timeout keeps the Tk after() animation chain
                    # (~25 FPS) running smoothly when no events arrive.
                    event = self._events.get(timeout=0.03)
                except queue.Empty:
                    self._pump()
                    continue

                if event[0] == "__shutdown__":
                    break

                if event[0] == "show":
                    _, title, message, ok, subject_label, subject, detail, ttl_ms = event
                    palette = STATUS_PALETTES["done"] if ok else STATUS_PALETTES["failed"]
                    self._show_popup_window(
                        title=title,
                        message=message,
                        palette=palette,
                        subject_label=subject_label,
                        subject=subject,
                        detail=detail,
                        ttl_ms=ttl_ms,
                    )
                elif event[0] == "show_rec":
                    _, mode, provider, device_label = event
                    self._show_recording_window(mode, provider, device_label)
                elif event[0] == "hide_rec":
                    self._hide_recording_window()

                self._pump()
        finally:
            self._hide_recording_window()
            self._destroy_popup_window()
            if self._root is not None:
                try:
                    self._root.destroy()
                except Exception:
                    pass
            self._root = None

    def _pump(self) -> None:
        if self._root is None:
            return
        try:
            self._root.update()
        except Exception:
            pass

    def _show_popup_window(
        self,
        title: str,
        message: str,
        palette: NotificationPalette,
        subject_label: str | None = None,
        subject: str | None = None,
        detail: str | None = None,
        ttl_ms: int | None = None,
    ) -> None:
        if self._root is None:
            return

        self._destroy_popup_window()

        window = tk.Toplevel(self._root)
        window.withdraw()
        window.overrideredirect(True)
        window.attributes("-topmost", True)
        window.configure(bg=palette.border)
        window.update_idletasks()
        _stamp_noactivate(window)

        outer = tk.Frame(window, bg=palette.border, padx=3, pady=3)
        outer.pack(fill="both", expand=True)

        body = tk.Frame(outer, bg=palette.accent)
        body.pack(fill="both", expand=True)

        for widget in (window, outer, body):
            widget.bind("<Button-1>", lambda _event: self._destroy_popup_window())

        tk.Label(
            body,
            text=title,
            font=("Segoe UI", 12, "bold"),
            fg=palette.title_fg,
            bg=palette.accent,
            anchor="w",
        ).pack(fill="x", padx=14, pady=(12, 4))

        if subject:
            subject_text = (
                f"{subject_label}: {subject}" if subject_label else subject
            )
            tk.Label(
                body,
                text=subject_text,
                font=("Consolas", 11, "bold"),
                fg=palette.text_fg,
                bg=palette.accent,
                anchor="w",
                justify="left",
                wraplength=560,
            ).pack(fill="x", padx=14)

        if detail:
            tk.Label(
                body,
                text=detail,
                font=("Segoe UI", 10),
                fg=palette.muted_fg,
                bg=palette.accent,
                anchor="w",
                justify="left",
                wraplength=560,
            ).pack(fill="x", padx=14, pady=(6, 0))

        tk.Label(
            body,
            text=message,
            font=("Segoe UI", 10),
            fg=palette.text_fg,
            bg=palette.accent,
            anchor="w",
            justify="left",
            wraplength=560,
        ).pack(fill="x", padx=14, pady=(8, 14))

        window.update_idletasks()
        width = window.winfo_reqwidth()
        height = window.winfo_reqheight()
        screen_w = window.winfo_screenwidth()
        screen_h = window.winfo_screenheight()
        x = max(16, screen_w - width - 28)
        y = max(16, screen_h - height - 56)
        _show_noactivate_at(window, x, y, width, height)

        self._popup_window = window
        ttl = self._default_popup_duration_ms if ttl_ms is None else max(1000, int(ttl_ms))
        self._popup_close_after_id = window.after(ttl, self._destroy_popup_window)

    def _destroy_popup_window(self) -> None:
        if self._popup_window is None:
            return
        try:
            if self._popup_close_after_id is not None:
                self._popup_window.after_cancel(self._popup_close_after_id)
        except Exception:
            pass
        self._popup_close_after_id = None
        try:
            self._popup_window.destroy()
        except Exception:
            pass
        self._popup_window = None

    # ── Live recording indicator ──────────────────────────────────────
    def _show_recording_window(
        self,
        mode: str,
        level_provider: Callable[[], float],
        device_label: str | None = None,
    ) -> None:
        if self._root is None:
            return
        self._hide_recording_window()

        palette = RECORDING_PALETTES.get(mode, RECORDING_PALETTES["voice"])
        label_text = RECORDING_LABELS.get(mode, "● Recording")

        window = tk.Toplevel(self._root)
        window.withdraw()
        window.overrideredirect(True)
        window.attributes("-topmost", True)
        window.configure(bg=palette.border)
        # Stamp WS_EX_NOACTIVATE before _show_noactivate so the window
        # never becomes foreground — otherwise the dictated paste loses
        # its target window.
        window.update_idletasks()
        _stamp_noactivate(window)

        outer = tk.Frame(window, bg=palette.border, padx=2, pady=2)
        outer.pack(fill="both", expand=True)
        body = tk.Frame(outer, bg=palette.accent)
        body.pack(fill="both", expand=True)

        tk.Label(
            body,
            text=label_text,
            font=("Segoe UI", 11, "bold"),
            fg=palette.title_fg,
            bg=palette.accent,
        ).pack(padx=16, pady=(8, 4))

        if device_label:
            tk.Label(
                body,
                text=device_label,
                font=("Segoe UI", 9),
                fg=palette.muted_fg,
                bg=palette.accent,
                justify="center",
                wraplength=320,
            ).pack(padx=16, pady=(0, 6))

        canvas_w, canvas_h = 320, 72
        canvas = tk.Canvas(
            body,
            width=canvas_w,
            height=canvas_h,
            bg=palette.accent,
            highlightthickness=0,
        )
        canvas.pack(padx=16, pady=(0, 10))

        window.update_idletasks()
        width = window.winfo_reqwidth()
        height = window.winfo_reqheight()
        screen_w = window.winfo_screenwidth()
        screen_h = window.winfo_screenheight()
        x = max(16, (screen_w - width) // 2)
        y = max(16, screen_h - height - 140)
        _show_noactivate_at(window, x, y, width, height)

        self._rec_window = window
        self._rec_canvas = canvas
        self._rec_palette = palette
        self._rec_level_provider = level_provider
        self._rec_levels.clear()
        for _ in range(self._rec_levels.maxlen or 0):
            self._rec_levels.append(0.0)

        self._tick_recording()

    def _tick_recording(self) -> None:
        window = self._rec_window
        canvas = self._rec_canvas
        palette = self._rec_palette
        if window is None or canvas is None or palette is None:
            return

        try:
            level = float(self._rec_level_provider()) if self._rec_level_provider else 0.0
        except Exception:
            level = 0.0
        # Symmetric one-pole low-pass: tracks the voice envelope without
        # the asymmetric "attack-then-decay" sawtooth ramps that peak-hold
        # smoothing produced. Each new sample is blended 50/50 with the
        # previous bar, so adjacent samples differ by at most half their
        # gap — yields a smooth, rounded waveform shape.
        prev = self._rec_levels[-1] if self._rec_levels else 0.0
        smoothed = prev * 0.5 + level * 0.5
        self._rec_levels.append(smoothed)

        canvas.delete("all")
        width = int(canvas.cget("width"))
        height = int(canvas.cget("height"))
        levels = list(self._rec_levels)
        n = len(levels)
        if n <= 0:
            self._rec_after_id = window.after(40, self._tick_recording)
            return

        mid = height // 2
        # dB scale + noise gate. Linear RMS has too much dynamic range
        # to show: speech RMS sits around 0.02–0.1 while background hum
        # is 0.001–0.003. Mapping in dB makes silence snap to zero and
        # normal speech land in the 50–80% range.
        floor_db, ceil_db = -55.0, -8.0
        db_range = ceil_db - floor_db
        stride = width / max(1, n - 1)
        max_half = (height - 4) / 2.0
        tops: list[tuple[float, float]] = []
        bots: list[tuple[float, float]] = []
        for i, lvl in enumerate(levels):
            if lvl <= 1e-5:
                norm = 0.0
            else:
                db = 20.0 * math.log10(lvl)
                norm = max(0.0, min(1.0, (db - floor_db) / db_range))
                norm = norm ** 0.7
            half = max(1.0, norm * max_half)
            x = i * stride
            tops.append((x, mid - half))
            bots.append((x, mid + half))

        # One filled polygon: top edge L→R, bottom edge R→L.
        # smooth=True asks Tk for a Bezier interpolation so the outline
        # is a continuous curve instead of a chain of straight segments.
        poly_points: list[float] = []
        for x, y in tops:
            poly_points.extend((x, y))
        for x, y in reversed(bots):
            poly_points.extend((x, y))
        canvas.create_polygon(
            *poly_points,
            fill=palette.border,
            outline=palette.border,
            smooth=True,
            splinesteps=24,
        )

        self._rec_after_id = window.after(40, self._tick_recording)

    def _hide_recording_window(self) -> None:
        window = self._rec_window
        after_id = self._rec_after_id
        self._rec_window = None
        self._rec_canvas = None
        self._rec_palette = None
        self._rec_level_provider = None
        self._rec_after_id = None
        if window is None:
            return
        try:
            if after_id is not None:
                window.after_cancel(after_id)
        except Exception:
            pass
        try:
            window.destroy()
        except Exception:
            pass
