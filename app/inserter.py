"""Text inserter — pastes text into the active application.

Uses clipboard + keybd_event(Shift+Insert) to paste into the window that
was active when the voice hotkey was pressed.
"""

import ctypes
import logging
import subprocess
import sys
import time
from pathlib import Path
from queue import Queue, Empty

import pyperclip

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

VK_CONTROL = 0x11
VK_SHIFT = 0x10
VK_INSERT = 0x2D
VK_V = 0x56
VK_MENU = 0x12
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004
SW_RESTORE = 9
CF_UNICODETEXT = 13
GMEM_MOVEABLE = 0x0002

ULONG_PTR = ctypes.c_ulonglong if ctypes.sizeof(ctypes.c_void_p) == 8 else ctypes.c_ulong


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", ctypes.c_ushort),
        ("wScan", ctypes.c_ushort),
        ("dwFlags", ctypes.c_uint),
        ("time", ctypes.c_uint),
        ("dwExtraInfo", ULONG_PTR),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_long),
        ("dy", ctypes.c_long),
        ("mouseData", ctypes.c_uint),
        ("dwFlags", ctypes.c_uint),
        ("time", ctypes.c_uint),
        ("dwExtraInfo", ULONG_PTR),
    ]


class INPUTUNION(ctypes.Union):
    # MOUSEINPUT must be a member even though we only inject keyboard
    # events: Win32 INPUT is a union sized to its largest member. Without
    # it, sizeof(INPUT) is 32 on x64 instead of the required 40, so the
    # cbSize we pass to SendInput is wrong, the call is rejected with
    # ERROR_INVALID_PARAMETER (87), and it returns sent=0 — the paste
    # silently no-ops. (The logged last_error=0 was misleading: windll
    # is not created with use_last_error, so ctypes.get_last_error()
    # never sees the real Win32 error.)
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT)]


class INPUT(ctypes.Structure):
    _fields_ = [
        ("type", ctypes.c_uint),
        ("union", INPUTUNION),
    ]

kernel32.GlobalAlloc.argtypes = [ctypes.c_uint, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = ctypes.c_void_p
kernel32.GlobalLock.argtypes = [ctypes.c_void_p]
kernel32.GlobalLock.restype = ctypes.c_void_p
kernel32.GlobalUnlock.argtypes = [ctypes.c_void_p]
kernel32.GlobalUnlock.restype = ctypes.c_bool
user32.OpenClipboard.argtypes = [ctypes.c_void_p]
user32.OpenClipboard.restype = ctypes.c_bool
user32.EmptyClipboard.argtypes = []
user32.EmptyClipboard.restype = ctypes.c_bool
user32.SetClipboardData.argtypes = [ctypes.c_uint, ctypes.c_void_p]
user32.SetClipboardData.restype = ctypes.c_void_p
user32.CloseClipboard.argtypes = []
user32.CloseClipboard.restype = ctypes.c_bool
user32.SendInput.argtypes = [ctypes.c_uint, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = ctypes.c_uint
user32.OpenInputDesktop.argtypes = [ctypes.c_uint, ctypes.c_bool, ctypes.c_uint]
user32.OpenInputDesktop.restype = ctypes.c_void_p
user32.SetThreadDesktop.argtypes = [ctypes.c_void_p]
user32.SetThreadDesktop.restype = ctypes.c_bool
user32.CloseDesktop.argtypes = [ctypes.c_void_p]
user32.CloseDesktop.restype = ctypes.c_bool
user32.GetThreadDesktop.argtypes = [ctypes.c_uint]
user32.GetThreadDesktop.restype = ctypes.c_void_p
user32.GetUserObjectInformationW.argtypes = [
    ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p,
    ctypes.c_uint, ctypes.POINTER(ctypes.c_uint),
]
user32.GetUserObjectInformationW.restype = ctypes.c_bool
kernel32.GetLastError.argtypes = []
kernel32.GetLastError.restype = ctypes.c_uint


def _win_error() -> int:
    """Real Win32 GetLastError for the current thread.

    `user32`/`kernel32` here are plain `ctypes.windll` handles created
    without `use_last_error`, so `ctypes.get_last_error()` would always
    report 0. Read the OS value directly instead — call this immediately
    after the API of interest, before any other Win32 call clears it.
    """
    return int(kernel32.GetLastError())

_DESKTOP_READOBJECTS = 0x0001
_DESKTOP_JOURNALPLAYBACK = 0x0020
_DESKTOP_WRITEOBJECTS = 0x0080
_DESKTOP_SWITCHDESKTOP = 0x0100
# Access mask we attach the thread's desktop with. The right that
# actually lets SendInput inject is DESKTOP_JOURNALPLAYBACK — once the
# thread is bound to a desktop handle opened WITHOUT it, SendInput is
# rejected with ERROR_ACCESS_DENIED (5) and returns sent=0, so the paste
# silently no-ops even on the local console. SWITCHDESKTOP lets
# SetThreadDesktop bind the input desktop; READOBJECTS/WRITEOBJECTS round
# out the read/write pair. (Verified empirically: dropping JOURNALPLAYBACK
# alone is enough to break injection.)
_DESKTOP_INJECT_ACCESS = (
    _DESKTOP_READOBJECTS
    | _DESKTOP_JOURNALPLAYBACK
    | _DESKTOP_WRITEOBJECTS
    | _DESKTOP_SWITCHDESKTOP
)
_UOI_NAME = 2


def _desktop_name(hdesk: int) -> str:
    """Best-effort name of a desktop handle (for diagnostic logs)."""
    if not hdesk:
        return "<null>"
    buf = ctypes.create_unicode_buffer(256)
    needed = ctypes.c_uint(0)
    ok = user32.GetUserObjectInformationW(
        ctypes.c_void_p(hdesk), _UOI_NAME, buf,
        ctypes.sizeof(buf), ctypes.byref(needed),
    )
    return buf.value if ok else "<?>"


def _attach_thread_to_input_desktop(
    log: logging.Logger | None = None,
) -> int:
    """Switch the calling thread to the active input desktop.

    Returns 1 on success, 0 if already on the right desktop (no-op),
    -1 on failure. The handle is intentionally NOT closed — the thread
    keeps the desktop binding for the rest of its life, and CloseDesktop
    on the currently-attached handle fails anyway.

    Why this exists: after a Windows session migration (notably RDP
    connect → disconnect → resume on local console), processes spawned
    in the "old" interactive desktop continue to inject input there
    while the OS routes all visible windows to a freshly-minted input
    desktop. SendInput then returns sent=0/last_error=0 — it succeeded
    from its own perspective, but the events landed on a desktop that
    no one is looking at.

    OpenInputDesktop always returns the desktop currently receiving
    input regardless of which one we're attached to; switching to it
    aligns our SendInput target with the user's visible windows.
    """
    try:
        my_tid = kernel32.GetCurrentThreadId()
        current = user32.GetThreadDesktop(my_tid)
        target = user32.OpenInputDesktop(0, False, _DESKTOP_INJECT_ACCESS)
        if not target:
            open_err = _win_error()
            if log is not None:
                log.warning(
                    "DESKTOP      | OpenInputDesktop failed last_error=%d",
                    open_err,
                )
            return -1
        if current and int(current) == int(target):
            user32.CloseDesktop(ctypes.c_void_p(target))
            return 0
        ok = user32.SetThreadDesktop(ctypes.c_void_p(target))
        set_err = _win_error()
        if not ok:
            if log is not None:
                log.warning(
                    "DESKTOP      | SetThreadDesktop failed last_error=%d "
                    "current=%s target=%s",
                    set_err,
                    _desktop_name(int(current) if current else 0),
                    _desktop_name(int(target)),
                )
            user32.CloseDesktop(ctypes.c_void_p(target))
            return -1
        if log is not None:
            log.info(
                "DESKTOP      | rebound thread current=%s -> input=%s",
                _desktop_name(int(current) if current else 0),
                _desktop_name(int(target)),
            )
        return 1
    except Exception:
        if log is not None:
            log.exception("DESKTOP      | attach to input desktop failed")
        return -1


def _copy_text_only(text: str) -> None:
    """Replace clipboard contents with CF_UNICODETEXT only."""
    data = (text + "\0").encode("utf-16le")
    handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
    if not handle:
        raise OSError("GlobalAlloc failed while setting clipboard text")
    locked = kernel32.GlobalLock(handle)
    if not locked:
        raise OSError("GlobalLock failed while setting clipboard text")
    try:
        ctypes.memmove(locked, data, len(data))
    finally:
        kernel32.GlobalUnlock(handle)

    if not user32.OpenClipboard(None):
        raise OSError("OpenClipboard failed while setting clipboard text")
    try:
        if not user32.EmptyClipboard():
            raise OSError("EmptyClipboard failed while setting clipboard text")
        if not user32.SetClipboardData(CF_UNICODETEXT, handle):
            raise OSError("SetClipboardData failed while setting clipboard text")
        handle = None
    finally:
        user32.CloseClipboard()


_MAPVK_VK_TO_VSC = 0


def _send_one_key(vk: int, keyup: bool) -> tuple[int, int]:
    """Inject a single key event (down or up) via SendInput.

    Populates the hardware scan code (MapVirtualKey) alongside the
    virtual key: some targets — notably terminals and Electron/UWP apps
    — read wScan rather than wVk, so a scan-code-less event arrives but
    the chord is never recognized.
    """
    scan = int(user32.MapVirtualKeyW(vk, _MAPVK_VK_TO_VSC))
    flags = KEYEVENTF_KEYUP if keyup else 0
    event = INPUT(1, INPUTUNION(KEYBDINPUT(vk, scan, flags, 0, 0)))
    sent = user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT))
    return int(sent), _win_error()


def _chord_sequence(
    mod_vks: list[int], key_vk: int,
) -> list[tuple[int, bool]]:
    """(vk, keyup) order for a chord: mods down, key down/up, mods up."""
    return (
        [(vk, False) for vk in mod_vks]
        + [(key_vk, False), (key_vk, True)]
        + [(vk, True) for vk in reversed(mod_vks)]
    )


def _send_chord(
    mod_vks: list[int], key_vk: int, gap: float = 0.012,
) -> tuple[int, int, int]:
    """Inject a modifier chord as separate, spaced SendInput events.

    Returns (events_sent, events_expected, last_error).

    Why one-at-a-time with a gap instead of a single batch: the OS
    accepts a zero-delay batch (SendInput returns the full count) but
    many apps process the key-down before they have registered the
    modifier key-down, so the chord never fires — injection "succeeds"
    yet nothing pastes. Spacing the events ~12 ms apart (like a real key
    press) makes the chord reliably recognized.

    Why SendInput instead of keybd_event: `keybd_event` is deprecated
    and after some session migrations (notably post-RDP) silently drops
    events into a queue that isn't attached to the active desktop.
    SendInput is the modern path and reports success per-event so we
    can log when the OS rejected the injection.
    """
    seq = _chord_sequence(mod_vks, key_vk)
    total = 0
    last_err = 0
    for vk, keyup in seq:
        sent, err = _send_one_key(vk, keyup)
        total += sent
        if sent == 0:
            last_err = err
        time.sleep(gap)
    return total, len(seq), last_err


# Paste shortcut -> (modifier VKs, main key VK). The chord is injected
# in order: modifiers down, key down, key up, modifiers up.
#   shift_insert  — universal GUI paste; survives RDP and most terminals
#   ctrl_v        — standard GUI paste (NOT honored by most terminals)
#   ctrl_shift_v  — the terminal/TUI paste chord (Windows Terminal, many
#                   Linux terminals); use when dictating into a console
_PASTE_COMBOS: dict[str, tuple[list[int], int]] = {
    "shift_insert": ([VK_SHIFT], VK_INSERT),
    "ctrl_v": ([VK_CONTROL], VK_V),
    "ctrl_shift_v": ([VK_CONTROL, VK_SHIFT], VK_V),
}


def _send_paste(hotkey: str, log: logging.Logger | None = None) -> None:
    """Send the configured paste shortcut to the foreground window."""
    mod_vks, key_vk = _PASTE_COMBOS.get(hotkey, _PASTE_COMBOS["ctrl_v"])
    sent, expected, last_err = _send_chord(mod_vks, key_vk)
    if log is not None:
        log.info(
            "PASTE_SEND   | hotkey=%s sent=%d/%d last_error=%d",
            hotkey, sent, expected, last_err,
        )
    if sent < expected:
        # Modern SendInput failed (UIPI, hook block, or desktop
        # mismatch). Fall back to the legacy keybd_event path — it
        # uses a different code path inside USER32 and occasionally
        # gets through when SendInput is rejected.
        for vk, keyup in _chord_sequence(mod_vks, key_vk):
            flags = KEYEVENTF_KEYUP if keyup else 0
            user32.keybd_event(vk, 0, flags, 0)
            time.sleep(0.005)


def _utf16_units(text: str) -> list[int]:
    data = text.encode("utf-16le")
    return [
        int.from_bytes(data[i:i + 2], "little")
        for i in range(0, len(data), 2)
    ]


def _send_unicode_unit(unit: int) -> None:
    events = (INPUT * 2)(
        INPUT(1, INPUTUNION(KEYBDINPUT(0, unit, KEYEVENTF_UNICODE, 0, 0))),
        INPUT(1, INPUTUNION(KEYBDINPUT(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0, 0))),
    )
    sent = user32.SendInput(2, events, ctypes.sizeof(INPUT))
    if sent != 2:
        raise OSError(
            f"SendInput failed while typing text; "
            f"sent={sent} last_error={_win_error()}"
        )


def _type_text(text: str, char_delay: float) -> None:
    for unit in _utf16_units(text):
        _send_unicode_unit(unit)
        if char_delay > 0:
            time.sleep(char_delay)


class TextInserter:
    """Inserts text into the target window via clipboard + Shift+Insert.

    Background threads enqueue text via paste().
    The main thread calls poll_and_paste() on each tick to dequeue,
    copy text to clipboard, and send Shift+Insert via keybd_event.
    The target window is captured when recording starts. Before sending
    the paste keystroke, we restore that foreground window so recording
    indicators and result popups do not receive the paste.
    """

    def __init__(
        self,
        mode: str = "clipboard",
        char_delay: float = 0.005,
        paste_hotkey: str = "ctrl_v",
        log: logging.Logger | None = None,
    ):
        self.mode = mode
        self.char_delay = char_delay
        self.log = log
        self.paste_hotkey = (
            paste_hotkey if paste_hotkey in _PASTE_COMBOS else "ctrl_v"
        )
        self._queue: Queue[str] = Queue()
        self._target_hwnd: int | None = None
        self._paste_worker: subprocess.Popen | None = None

    def capture_target_window(self) -> None:
        """Remember the active window at hotkey press time."""
        try:
            hwnd = int(user32.GetForegroundWindow())
        except Exception:
            hwnd = 0
        self._target_hwnd = hwnd or None
        if self.log is not None:
            self.log.info("PASTE_TARGET | captured hwnd=0x%X", hwnd)

    def _restore_target_window(self) -> None:
        """Bring the captured target window to the foreground.

        Windows aggressively blocks `SetForegroundWindow` from non-
        foreground processes — and `focus_lock.py` cranks the timeout
        to 10 min, which makes the block essentially permanent during a
        Whisper session. We work around it with two well-known tricks:

        1. Phantom Alt keystroke — Windows treats an Alt press as a
           genuine user input event, which momentarily grants the
           current thread foreground rights.
        2. AttachThreadInput — share an input queue with the current
           foreground thread and the target's thread, so SetFocus +
           SetForegroundWindow are processed as if we already owned
           the foreground.

        Combined they reliably restore focus across the cases that
        previously left the dictated paste landing nowhere.
        """
        hwnd = self._target_hwnd
        if not hwnd:
            return
        try:
            if not user32.IsWindow(hwnd):
                return
            if user32.IsIconic(hwnd):
                user32.ShowWindow(hwnd, SW_RESTORE)
            if user32.GetForegroundWindow() == hwnd:
                return

            # Phantom Alt — grants foreground rights to this thread.
            user32.keybd_event(VK_MENU, 0, 0, 0)
            user32.keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0)

            current_fg = user32.GetForegroundWindow()
            my_tid = kernel32.GetCurrentThreadId()
            fg_tid = (
                user32.GetWindowThreadProcessId(current_fg, None)
                if current_fg else 0
            )
            target_tid = user32.GetWindowThreadProcessId(hwnd, None)
            attached_fg = False
            attached_target = False
            try:
                if fg_tid and fg_tid != my_tid:
                    attached_fg = bool(
                        user32.AttachThreadInput(my_tid, fg_tid, True)
                    )
                if target_tid and target_tid not in (my_tid, fg_tid):
                    attached_target = bool(
                        user32.AttachThreadInput(my_tid, target_tid, True)
                    )
                user32.BringWindowToTop(hwnd)
                user32.SetForegroundWindow(hwnd)
                user32.SetFocus(hwnd)
            finally:
                if attached_fg:
                    user32.AttachThreadInput(my_tid, fg_tid, False)
                if attached_target:
                    user32.AttachThreadInput(my_tid, target_tid, False)

            time.sleep(0.05)
            if self.log is not None:
                fg_after = int(user32.GetForegroundWindow())
                self.log.info(
                    "PASTE_FOCUS  | target=0x%X foreground_after=0x%X match=%s",
                    int(hwnd), fg_after, fg_after == int(hwnd),
                )
        except Exception:
            if self.log is not None:
                self.log.exception("PASTE_WARN   | restore target window failed")

    def _ensure_paste_worker(self) -> subprocess.Popen:
        proc = self._paste_worker
        if proc is not None and proc.poll() is None and proc.stdin is not None:
            return proc

        startupinfo = None
        if sys.platform == "win32":
            startupinfo = subprocess.STARTUPINFO()
            startupinfo.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            startupinfo.wShowWindow = 0

        worker = Path(__file__).with_name("_paste_worker.py")
        self._paste_worker = subprocess.Popen(
            [sys.executable, str(worker)],
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            text=True,
            startupinfo=startupinfo,
        )
        return self._paste_worker

    def paste(self, text: str) -> bool:
        """Enqueue text for pasting (called from any thread)."""
        if not text:
            return False
        self._queue.put(text)
        return True

    def paste_now(self, text: str) -> bool:
        """Copy and insert immediately, before any notification can steal focus."""
        if not text:
            return False
        try:
            # Rebind this daemon thread to the active input desktop
            # before any SendInput. Survives post-RDP session migration
            # where the old "Default" desktop is no longer the one
            # receiving input — without this, SendInput silently returns
            # sent=0 and the paste lands nowhere.
            _attach_thread_to_input_desktop(log=self.log)
            _copy_text_only(text)
            time.sleep(0.02)
            self._restore_target_window()
            if self.mode == "typing":
                try:
                    _type_text(text, self.char_delay)
                except Exception:
                    if self.log is not None:
                        self.log.exception("PASTE_ERROR  | unicode typing failed")
                    _send_paste("shift_insert", log=self.log)
            else:
                _send_paste(self.paste_hotkey, log=self.log)
            time.sleep(0.05)
            return True
        except Exception as e:
            if self.log is not None:
                self.log.exception("PASTE_ERROR  | paste_now failed")
            print(f"Paste error: {e}")
            return False

    def copy_to_clipboard(self, text: str) -> None:
        """Just copy text to clipboard without pasting (for final full text)."""
        if text:
            try:
                _copy_text_only(text)
            except Exception:
                pyperclip.copy(text)

    def poll_and_paste(self) -> None:
        """Paste ONE pending item.  Called from main thread every ~10ms."""
        try:
            text = self._queue.get_nowait()
        except Empty:
            return

        self.paste_now(text)

    def shutdown(self) -> None:
        proc = self._paste_worker
        self._paste_worker = None
        if proc is None:
            return
        try:
            if proc.stdin is not None:
                proc.stdin.close()
        except Exception:
            pass
        try:
            proc.terminate()
        except Exception:
            pass
