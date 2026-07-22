"""Unix-socket trigger transport for the Linux hotkey backend.

The compositor (Hyprland) calls short CLI invocations like
``python main.py --trigger voice press`` whenever the bound key fires.
Those invocations connect to a Unix socket owned by the running daemon
and send a single line describing the event. The daemon's
``IpcHotkeyManager`` reads the line and runs the matching callback on
its own thread.

Wire protocol (newline-terminated UTF-8):

    <action> <name>            # action ∈ {press, release, tap}

Examples:

    press voice
    release voice
    tap screenshot

The trigger CLI is also exposed via :func:`trigger_cli` so it can be
invoked from ``main.py --trigger ...`` without re-importing the whole
app subsystem.
"""

from __future__ import annotations

import json
import logging
import os
import socket
import stat
import sys
import threading
import time
import traceback
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional


_log = logging.getLogger(__name__)


def default_socket_path() -> Path:
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    base = Path(runtime) if runtime else Path("/tmp")
    return base / f"whisper-tool.{os.getuid()}.sock"


def socket_path() -> Path:
    override = os.environ.get("WHISPER_TOOL_SOCKET")
    return Path(override) if override else default_socket_path()


# ── Daemon side ────────────────────────────────────────────────────────────

@dataclass
class _Binding:
    name: str          # logical name, e.g. "voice" / "screenshot"
    mode: str          # "hold" or "toggle"
    on_press: Optional[Callable[[], None]] = None
    on_release: Optional[Callable[[], None]] = None
    on_tap: Optional[Callable[[], None]] = None


class IpcHotkeyManager:
    """Drop-in replacement for ``app.hotkey.HotkeyManager`` on Linux.

    Same surface: ``add_hold(name, on_press, on_release)``,
    ``add_toggle(name, on_tap)``, ``set_tick(fn)``, ``start``, ``stop``,
    ``wait``. ``name`` here is treated as a label, not a key spec —
    the compositor decides which physical key triggers it.
    """

    def __init__(self, log: Optional[logging.Logger] = None) -> None:
        self._log = log
        self._bindings: dict[str, _Binding] = {}
        self._tick: Optional[Callable[[], None]] = None
        self._sock: Optional[socket.socket] = None
        self._path = socket_path()
        self._running = False
        self._stop_event = threading.Event()
        self._server_thread: Optional[threading.Thread] = None
        # Track which bindings are currently in "held" state so a stray
        # ``release`` without a matching ``press`` doesn't fire.
        self._held: dict[str, bool] = {}

    # API surface that mirrors HotkeyManager ------------------------------

    def add_hold(
        self,
        hotkey: str,
        on_press: Callable[[], None],
        on_release: Callable[[], None],
    ) -> None:
        name = _normalize(hotkey)
        self._reject_duplicate(name)
        self._bindings[name] = _Binding(
            name=name, mode="hold", on_press=on_press, on_release=on_release,
        )
        self._held[name] = False

    def add_toggle(self, hotkey: str, on_tap: Callable[[], None]) -> None:
        name = _normalize(hotkey)
        self._reject_duplicate(name)
        self._bindings[name] = _Binding(name=name, mode="toggle", on_tap=on_tap)

    def set_tick(self, fn: Callable[[], None]) -> None:
        self._tick = fn

    def _reject_duplicate(self, name: str) -> None:
        if name in self._bindings:
            raise ValueError(f"Hotkey trigger already bound: {name!r}")

    def start(self) -> None:
        self._open_socket()
        self._running = True
        self._server_thread = threading.Thread(
            target=self._serve, name="ipc-hotkey", daemon=True,
        )
        self._server_thread.start()

    def stop(self) -> None:
        self._running = False
        self._stop_event.set()
        try:
            if self._sock is not None:
                self._sock.close()
        except Exception:
            pass
        try:
            if self._path.exists():
                self._path.unlink()
        except OSError:
            pass

    def wait(self) -> None:
        # Park the main thread, pumping the optional tick callback so
        # the inserter queue still drains. Exits on KeyboardInterrupt.
        try:
            while self._running and not self._stop_event.is_set():
                if self._tick is not None:
                    try:
                        self._tick()
                    except Exception:
                        if self._log is not None:
                            self._log.exception(
                                "TICK_EXC     | tick callback raised"
                            )
                self._stop_event.wait(timeout=0.05)
                if self._stop_event.is_set():
                    break
        except KeyboardInterrupt:
            raise

    # Internals -----------------------------------------------------------

    def _open_socket(self) -> None:
        try:
            if self._path.exists():
                self._path.unlink()
        except OSError:
            pass
        self._path.parent.mkdir(parents=True, exist_ok=True)
        self._sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self._sock.bind(str(self._path))
        # Owner-only — same access bits as XDG_RUNTIME_DIR typically uses.
        try:
            os.chmod(self._path, stat.S_IRUSR | stat.S_IWUSR)
        except OSError:
            pass
        self._sock.listen(8)
        if self._log is not None:
            self._log.info("IPC_LISTEN   | socket=%s", self._path)

    def _serve(self) -> None:
        assert self._sock is not None
        sock = self._sock
        sock.settimeout(0.5)
        while self._running:
            try:
                conn, _addr = sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            try:
                conn.settimeout(1.0)
                with conn:
                    data = b""
                    while b"\n" not in data and len(data) < 4096:
                        chunk = conn.recv(1024)
                        if not chunk:
                            break
                        data += chunk
                    line = data.split(b"\n", 1)[0].decode("utf-8", "replace")
                    response = self._dispatch(line.strip())
                    try:
                        conn.sendall((response + "\n").encode("utf-8"))
                    except OSError:
                        pass
            except Exception:
                if self._log is not None:
                    self._log.exception("IPC_EXC      | accept loop error")

    def _dispatch(self, line: str) -> str:
        if not line:
            return "ERR empty"
        parts = line.split()
        action = parts[0].lower()
        name = _normalize(parts[1]) if len(parts) > 1 else ""
        if not name:
            return "ERR missing name"
        binding = self._bindings.get(name)
        if binding is None:
            return f"ERR unknown {name}"
        if action == "press":
            if binding.mode != "hold":
                return f"ERR mode {binding.mode} got press"
            if self._held.get(name):
                return "OK already-pressed"
            self._held[name] = True
            self._fire(binding, "press", binding.on_press)
            return "OK"
        if action == "release":
            if binding.mode != "hold":
                return f"ERR mode {binding.mode} got release"
            if not self._held.get(name):
                return "OK not-pressed"
            self._held[name] = False
            self._fire(binding, "release", binding.on_release)
            return "OK"
        if action == "tap":
            if binding.mode != "toggle":
                return f"ERR mode {binding.mode} got tap"
            self._fire(binding, "tap", binding.on_tap)
            return "OK"
        return f"ERR action {action}"

    def _fire(
        self,
        binding: _Binding,
        event: str,
        fn: Optional[Callable[[], None]],
    ) -> None:
        if fn is None:
            return

        def runner() -> None:
            try:
                fn()
            except Exception:
                tb = traceback.format_exc()
                if self._log is not None:
                    self._log.error(
                        "HOTKEY_EXC   | hotkey=%s event=%s\n%s",
                        binding.name, event, tb.rstrip(),
                    )
                sys.stderr.write(
                    f"\n[HOTKEY_EXC {binding.name} {event}]\n{tb}\n"
                )

        threading.Thread(target=runner, daemon=True).start()


def _normalize(name: str) -> str:
    return (name or "").strip().lower()


# ── Client side (CLI trigger) ──────────────────────────────────────────────

def send_trigger(action: str, name: str, timeout: float = 2.0) -> str:
    """Connect to the daemon socket and send a single trigger line.

    Returns the server's response string (e.g. ``"OK"``). Raises on
    connection failure so the CLI can surface a clear error.
    """
    path = socket_path()
    if not path.exists():
        raise RuntimeError(
            f"Trigger socket {path} not found — is `python main.py` running?"
        )
    line = f"{action} {name}\n".encode("utf-8")
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(timeout)
        sock.connect(str(path))
        sock.sendall(line)
        data = b""
        while True:
            chunk = sock.recv(1024)
            if not chunk:
                break
            data += chunk
            if b"\n" in data:
                break
    return data.decode("utf-8", "replace").strip()


def trigger_cli(argv: list[str]) -> int:
    """``argv`` is everything after ``--trigger``. Returns shell exit code."""
    if not argv:
        sys.stderr.write(
            "usage: main.py --trigger <name> [press|release|tap]\n"
        )
        return 2
    name = argv[0]
    action = (argv[1] if len(argv) > 1 else "tap").lower()
    try:
        response = send_trigger(action, name)
    except Exception as e:
        sys.stderr.write(f"trigger error: {e}\n")
        return 1
    print(response)
    return 0 if response.startswith("OK") else 1
