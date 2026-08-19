"""Whisper Voice Input + Screen Capture — unified system-wide hotkeys.

Voice (push-to-talk):
    Hold   F21 (default) — speak — release: transcription pasted & copied.
    Hold   F19 (default) — speak a command — release: command executed.
                            Transcribed with language forced to English
                            (see config `command_language`). Example:
                            "task kill revit" → kills all revit* processes.

Screen capture (tap-to-toggle):
    Tap    F20 — select region, tap F20 again — GIF + MP4 + frame grid saved.
    Tap    F17 — plain screenshot: select region on a frozen snapshot,
                  PNG saved + path copied to clipboard immediately.
    Tap    F18 — annotated screenshot: select region, draw strokes, then
                  save from the annotator; multiple windows may stay open.

OS actions (tap-to-toggle):
    Tap    Ctrl+F17 — focus-steal lock: blocks platform-specific activation
                       requests. Tap again to restore the prior policy.

Every event is appended to <screen.output_dir>/activity.log so you can
review your day at a glance.

Usage:
    python main.py                         # use config.yaml
    python main.py --config my_config.yaml
"""

import os
import sys

# Trigger fast-path — Hyprland fires `python main.py --trigger NAME ACTION`
# on every keypress, so this branch must avoid the heavy imports below
# (faster-whisper alone adds ~400ms to startup). Cuts hotkey latency from
# ~600ms to ~100ms, which also stops Hyprland from dropping release events
# while a slow press-process is still booting.
if "--trigger" in sys.argv:
    from app.platform.linux_ipc import trigger_cli
    _idx = sys.argv.index("--trigger")
    sys.exit(trigger_cli(sys.argv[_idx + 1:]))

from app import platform

# Platform bootstrap: Windows wires up CUDA DLL paths and per-monitor
# DPI awareness here; Linux is a no-op.
platform.bootstrap()


import argparse
import platform as py_platform
import threading
import time
import traceback
from datetime import datetime
from pathlib import Path

from colorama import Fore, Style, init as colorama_init

from app.config import Config
from app.audio_devices import (
    list_input_devices,
    match_input_devices,
    normalize_device_ref,
)
from app.input_override import InputChange, InputDeviceOverride
from app.recorder import AudioRecorder, audio_levels
from app.transcriber import Transcriber
from app.inserter import TextInserter
from app.activity_log import get_logger
from app.screen import ScreenController
from app import commands
from app import focus_lock
from app.endpoint_monitor import EndpointMonitor


# ── UI helpers ──────────────────────────────────────────────────────────────

def timestamp() -> str:
    return datetime.now().strftime("%H:%M:%S")


def print_status(msg: str, color: str = Fore.WHITE) -> None:
    print(f"  {color}[{timestamp()}]{Style.RESET_ALL} {msg}")


def print_banner(config: Config, device: str, microphone: str) -> None:
    gpu_icon = "✓ CUDA" if device == "cuda" else "CPU"
    print()


    print(f"  {Fore.CYAN}{'═' * 60}{Style.RESET_ALL}")
    print(f"  {Fore.CYAN}  Whisper Voice Input + Screen Capture{Style.RESET_ALL}")
    print(f"  {Fore.CYAN}{'─' * 60}{Style.RESET_ALL}")
    print(f"    Model          : {Fore.YELLOW}{config.model_size}{Style.RESET_ALL}")
    print(f"    Language       : {Fore.YELLOW}{config.language}{Style.RESET_ALL}")
    if config.language == "auto" and config.allowed_languages:
        print(f"    Allowed langs  : {Fore.YELLOW}{', '.join(config.allowed_languages)}{Style.RESET_ALL}")
    print(f"    Microphone     : {Fore.YELLOW}{microphone}{Style.RESET_ALL} (capture sr: {config.input_sample_rate})")
    print(f"    Device         : {Fore.YELLOW}{gpu_icon}{Style.RESET_ALL}")
    print(f"    Voice hotkey   : {Fore.GREEN}{config.hotkey.upper()}{Style.RESET_ALL} (hold to record)")
    print(f"    Command hotkey : {Fore.GREEN}{config.command_hotkey.upper()}{Style.RESET_ALL} (hold, speak a command, release)")
    print(f"    Focus-lock     : {Fore.GREEN}{config.focus_lock_hotkey.upper()}{Style.RESET_ALL} (tap to block focus-steal, tap again to release)")
    if config.focus_lock_auto_enable:
        print(f"    Focus-lock auto: {Fore.GREEN}enabled{Style.RESET_ALL} on startup")
    if config.screen.enabled:
        print(f"    Video hotkey   : {Fore.GREEN}{config.screen.video_hotkey.upper()}{Style.RESET_ALL} (tap to toggle)")
        print(f"    Shot hotkey    : {Fore.GREEN}{config.screen.screenshot_hotkey.upper()}{Style.RESET_ALL} (tap — plain)")
        print(f"    Shot+edit      : {Fore.GREEN}{config.screen.screenshot_edit_hotkey.upper()}{Style.RESET_ALL} (tap, draw, save in annotator)")
        print(f"    Output dir     : {Fore.YELLOW}{Path(config.screen.output_dir).expanduser()}{Style.RESET_ALL}")
    else:
        print(f"    Screen capture : {Fore.YELLOW}disabled{Style.RESET_ALL}")
    print(f"  {Fore.CYAN}{'─' * 60}{Style.RESET_ALL}")
    print(f"    Press {Fore.RED}Ctrl+C{Style.RESET_ALL} to exit.")
    print(f"  {Fore.CYAN}{'═' * 60}{Style.RESET_ALL}")
    print()


# ── Voice beeps ─────────────────────────────────────────────────────────────
# Beeps now live in :mod:`app.platform`; these short aliases keep the
# call sites below tidy and let unit tests stub a single name.

_SILENT_RMS = 1e-4
_SILENT_PEAK = 1e-3
_AUDIO_START_TIMEOUT_S = 3.0


voice_beep_start = platform.voice_beep_start
voice_beep_stop = platform.voice_beep_stop
voice_beep_error = platform.voice_beep_error


# ── Diagnostic hooks ────────────────────────────────────────────────────────

def install_exception_hooks(log) -> None:
    """Route every uncaught exception — main thread or daemon — to `log`.

    Without this, exceptions in background threads (audio finalize,
    hotkey callbacks, screen worker) die silently: the thread stops,
    the user sees nothing. `threading.excepthook` catches those. The
    `sys.excepthook` override logs anything that escapes the main loop
    before re-delegating to the original handler so the console still
    shows the traceback.
    """
    original_sys_hook = sys.excepthook

    def _sys_hook(exc_type, exc_value, exc_tb):
        if not issubclass(exc_type, (KeyboardInterrupt, SystemExit)):
            tb = "".join(traceback.format_exception(exc_type, exc_value, exc_tb))
            try:
                log.critical("UNCAUGHT     | main thread\n%s", tb.rstrip())
            except Exception:
                pass
        original_sys_hook(exc_type, exc_value, exc_tb)

    def _thread_hook(args):
        if issubclass(args.exc_type, (SystemExit, KeyboardInterrupt)):
            return
        tb = "".join(traceback.format_exception(
            args.exc_type, args.exc_value, args.exc_traceback
        ))
        thread_name = args.thread.name if args.thread is not None else "?"
        try:
            log.critical(
                "UNCAUGHT     | thread=%s\n%s", thread_name, tb.rstrip(),
            )
        except Exception:
            pass
        sys.stderr.write(f"\n[UNCAUGHT thread={thread_name}]\n{tb}\n")

    sys.excepthook = _sys_hook
    threading.excepthook = _thread_hook


# ── Main application ────────────────────────────────────────────────────────

class App:
    def __init__(self, config: Config):
        self.config = config
        self.device = config.effective_device

        # Shared file logger — voice + screen events in one place.
        self.log = get_logger(Path(config.screen.output_dir).expanduser())

        # Voice subsystem. The tray can override the configured microphone
        # at runtime through a sentinel file (see app/input_override.py).
        self._input_override = InputDeviceOverride(log=self.log)
        self._input_device = self._resolve_input_device(
            self._input_override.read()
        )
        self.audio_recorder = self._create_audio_recorder()
        self.transcriber = Transcriber(
            model_size=config.model_size,
            device=self.device,
            compute_type=config.effective_compute_type,
            beam_size=config.beam_size,
            language=config.language,
            allowed_languages=config.allowed_languages,
        )
        self.inserter = TextInserter(
            mode=config.insert_mode,
            paste_hotkey=config.paste_hotkey,
            log=self.log,
        )
        self.notifier = platform.make_notifier()
        self.endpoint_monitor = EndpointMonitor(
            config.endpoint_monitor_path,
            notifier=self.notifier,
            log=self.log,
        )
        shutdown_file = os.environ.get("WHISPER_SHUTDOWN_FILE")
        self.shutdown_file = Path(shutdown_file) if shutdown_file else None
        if self.shutdown_file is not None:
            try:
                self.shutdown_file.parent.mkdir(parents=True, exist_ok=True)
                self.shutdown_file.unlink(missing_ok=True)
            except Exception:
                self.log.exception("SHUTDOWN     | failed to prepare sentinel")

        # Screen subsystem (optional)
        self.screen: ScreenController | None = None
        if config.screen.enabled:
            self.screen = ScreenController(
                config.screen,
                self.log,
                notifier=self.notifier,
            )

        # Unified hotkey manager (Windows: polling, Linux: IPC socket)
        self.hotkey_mgr = platform.make_hotkey_manager(log=self.log)
        self.hotkey_mgr.add_hold(
            config.hotkey,
            on_press=self._on_voice_press,
            on_release=self._on_voice_release,
        )
        self.hotkey_mgr.add_hold(
            config.command_hotkey,
            on_press=self._on_command_press,
            on_release=self._on_command_release,
        )
        self.hotkey_mgr.add_toggle(
            config.focus_lock_hotkey, self._on_focus_lock_toggle,
        )
        if self.screen is not None:
            self.hotkey_mgr.add_toggle(
                config.screen.video_hotkey, self.screen.post_video_toggle,
            )
            self.hotkey_mgr.add_toggle(
                config.screen.screenshot_hotkey, self.screen.post_screenshot,
            )
            self.hotkey_mgr.add_toggle(
                config.screen.screenshot_edit_hotkey,
                self.screen.post_screenshot_edit,
            )
        self.hotkey_mgr.set_tick(self._poll_runtime)

        self._processing = False
        self._recording = False
        # "voice" | "command" | None — distinguishes which release handler
        # should fire when the shared audio_recorder stops.
        self._recording_mode: str | None = None
        self._lock = threading.Lock()

    def _shorten(self, text: str, limit: int = 220) -> str:
        text = " ".join(text.split())
        if len(text) <= limit:
            return text
        return text[: limit - 3].rstrip() + "..."

    def _notify(
        self,
        title: str,
        message: str,
        ok: bool,
        subject_label: str | None = None,
        subject: str | None = None,
        detail: str | None = None,
    ) -> None:
        self.notifier.show_event(
            title=title,
            message=message,
            ok=ok,
            subject_label=subject_label,
            subject=subject,
            detail=detail,
        )

    def _show_recording(self, mode: str) -> None:
        show = getattr(self.notifier, "show_recording", None)
        if show is not None:
            show(
                mode,
                lambda: self.audio_recorder.current_level,
                self.audio_recorder.active_device_label,
            )

    def _hide_recording(self) -> None:
        hide = getattr(self.notifier, "hide_recording", None)
        if hide is not None:
            hide()

    def _create_audio_recorder(self) -> AudioRecorder:
        return AudioRecorder(
            sample_rate=self.config.sample_rate,
            device=self._input_device,
            input_sample_rate=self.config.input_sample_rate,
            keepalive_ms=self.config.input_keepalive_ms,
            log=self.log,
        )

    def _resolve_input_device(self, override: str | None) -> str | int | None:
        """Microphone reference in force: a tray override beats config.yaml."""
        if override is None:
            return normalize_device_ref(self.config.input_device)
        return normalize_device_ref(override)

    def _describe_input_device(self, device: str | int | None) -> str:
        """Best available name for a microphone reference."""
        matches = match_input_devices(device)
        if matches:
            return matches[0].label
        if device is None:
            return "system default"
        return str(device)

    def _input_subject(self) -> str:
        """Microphone name for the "Input:" line of a popup."""
        return self.audio_recorder.active_device_label

    def _start_audio_for_mode(self, mode: str) -> bool:
        recorder = self.audio_recorder
        result: dict[str, object] = {"error": None}

        def worker() -> None:
            try:
                recorder.start()
            except Exception as e:
                result["error"] = e

        thread = threading.Thread(
            target=worker,
            name=f"audio-{mode}-start",
            daemon=True,
        )
        thread.start()
        thread.join(timeout=_AUDIO_START_TIMEOUT_S)

        if thread.is_alive():
            with self._lock:
                if self._recording_mode == mode:
                    self._recording = False
                    self._recording_mode = None
                self._hide_recording()
                if self.audio_recorder is recorder:
                    self.audio_recorder = self._create_audio_recorder()
            self.log.warning(
                "AUDIO_WARN   | %s start timed out after %.1fs; recorder replaced",
                mode, _AUDIO_START_TIMEOUT_S,
            )
            print_status("Microphone start timed out; recorder reset.", Fore.RED)
            if self.config.sound_feedback:
                voice_beep_error()
            self._notify(
                title="Voice Input Failed",
                message=(
                    "The selected microphone did not start in time. "
                    "Recorder was reset; check input_device if this repeats."
                ),
                ok=False,
                subject_label="Input",
                subject=self._input_subject(),
            )
            return False

        if result["error"] is not None:
            error = result["error"]
            with self._lock:
                if self._recording_mode == mode:
                    self._recording = False
                    self._recording_mode = None
                self._hide_recording()
            self.log.error(
                "AUDIO_ERROR  | %s start failed: %s",
                mode,
                error,
                exc_info=(type(error), error, error.__traceback__),
            )
            print_status(f"Microphone start failed: {error}", Fore.RED)
            if self.config.sound_feedback:
                voice_beep_error()
            self._notify(
                title="Voice Input Failed",
                message=f"Could not start microphone recording: {error}",
                ok=False,
                subject_label="Input",
                subject=self._input_subject(),
            )
            return False

        with self._lock:
            still_active = (
                self.audio_recorder is recorder
                and self._recording
                and self._recording_mode == mode
            )
            if still_active:
                self._show_recording(mode)

        if not still_active:
            try:
                recorder.stop()
            except Exception:
                self.log.exception(
                    "AUDIO_ERROR  | stale %s recording stop failed", mode,
                )
            return False

        return True

    def _is_silent_audio(self, rms: float, peak: float) -> bool:
        return rms < _SILENT_RMS and peak < _SILENT_PEAK

    def _log_audio_levels(
        self,
        label: str,
        audio,
        duration: float,
    ) -> tuple[float, float]:
        rms, peak = audio_levels(audio)
        self.log.info(
            "%s_AUDIO  | duration=%.2fs samples=%d rms=%.6f peak=%.6f input=%s",
            label,
            duration,
            len(audio),
            rms,
            peak,
            self.audio_recorder.describe_input(),
        )
        return rms, peak

    def _poll_runtime(self) -> None:
        self.inserter.poll_and_paste()
        self._poll_input_override()
        self._poll_shutdown_sentinel()

    def _poll_shutdown_sentinel(self) -> None:
        if self.shutdown_file is None:
            return
        try:
            if self.shutdown_file.exists():
                self.log.info("SHUTDOWN     | sentinel requested stop")
                self.shutdown_file.unlink(missing_ok=True)
                self.hotkey_mgr.stop()
        except Exception:
            self.log.exception("SHUTDOWN     | sentinel check failed")

    def _poll_input_override(self) -> None:
        """Adopt a microphone the tray picked while we were idle."""
        with self._lock:
            busy = self._recording or self._processing
        # Leave the change unread while busy: the next idle tick picks it
        # up, instead of switching the device mid-dictation.
        if busy:
            return
        change = self._input_override.poll()
        if change is not None:
            self._apply_input_change(change)

    def _apply_input_change(self, change: InputChange) -> None:
        device = self._resolve_input_device(change.override)
        if device == self._input_device:
            return
        self._input_device = device
        try:
            self.audio_recorder.set_device(device)
        except Exception:
            self.log.exception("AUDIO_ERROR  | microphone switch failed")
            return

        label = self._describe_input_device(device)
        self.log.info("AUDIO_INPUT  | switched to %s", label)
        print_status(f"Microphone switched: {label}", Fore.CYAN)
        self._notify(
            title="Microphone Switched",
            message="Voice input now records from this device.",
            ok=True,
            subject_label="Input",
            subject=label,
        )
        threading.Thread(
            target=self._warmup_after_switch,
            name="audio-switch-warmup",
            daemon=True,
        ).start()

    def _warmup_after_switch(self) -> None:
        try:
            self._warmup_microphone()
        except Exception:
            self.log.exception("AUDIO_ERROR  | warmup after switch failed")

    def _auto_enable_focus_lock(self) -> None:
        if not self.config.focus_lock_auto_enable:
            return
        try:
            before, after, adopted = focus_lock.ensure_locked()
        except Exception:
            self.log.exception("FOCUS_ERROR  | auto-enable failed")
            print_status(
                "Focus-lock auto-enable failed (see activity.log)",
                Fore.RED,
            )
            self._notify(
                title="Focus Lock Failed",
                message="Could not auto-enable focus lock. See activity.log for details.",
                ok=False,
                subject_label="Feature",
                subject="focus-lock",
            )
            return

        if adopted:
            self.log.info(
                "FOCUS_LOCK   | AUTO | adopted existing timeout=%dms",
                after,
            )
            print_status("Focus lock already active.", Fore.GREEN)
            message = (
                "Protection was already active from a previous session. "
                "This run adopted it and will restore it cleanly on exit."
            )
        else:
            self.log.info(
                "FOCUS_LOCK   | AUTO | prev_timeout=%dms new_timeout=%dms",
                before, after,
            )
            print_status("Focus lock auto-enabled.", Fore.GREEN)
            message = (
                f"Foreground lock timeout changed from {before}ms to {after}ms."
            )

        self._notify(
            title="Focus Lock Enabled",
            message=message,
            ok=True,
            subject_label="Feature",
            subject="focus-lock",
            detail="Auto-enabled on startup.",
        )

    def _warmup_microphone(self, timeout_s: float = 5.0) -> None:
        """Warm up the input stream without letting PortAudio block startup."""
        result: dict[str, object] = {"done": False, "error": None}

        def worker() -> None:
            try:
                self.audio_recorder.warmup()
                result["done"] = True
            except Exception as e:
                result["error"] = e
                result["done"] = True

        thread = threading.Thread(
            target=worker,
            name="audio-warmup",
            daemon=True,
        )
        thread.start()
        thread.join(timeout=timeout_s)

        if thread.is_alive():
            self.log.warning(
                "AUDIO_WARN   | warmup timed out after %.1fs; continuing startup",
                timeout_s,
            )
            print_status(
                f"Microphone warmup timed out after {timeout_s:.1f}s; continuing.",
                Fore.YELLOW,
            )
            self._notify(
                title="Microphone Warmup Timed Out",
                message="Startup continued, but the selected microphone may be slow or unavailable.",
                ok=False,
                subject_label="Input",
                subject=self._input_subject(),
            )
            # The old recorder may still be stuck inside PortAudio while
            # holding its lock. Replace it so hotkey recording has a fresh
            # recorder instance instead of blocking on that lock.
            self.audio_recorder = self._create_audio_recorder()
            return

        if result["error"] is not None:
            raise result["error"]

        input_desc = self.audio_recorder.describe_input()
        self.log.info("AUDIO_INPUT  | %s", input_desc)
        print_status(f"Microphone ready: {input_desc}", Fore.CYAN)

    def run(self) -> None:
        colorama_init()

        self.log.info(
            "BOOT         | python=%s platform=%s backend=%s device=%s model=%s argv=%s",
            py_platform.python_version(),
            py_platform.platform(),
            platform.PLATFORM_NAME,
            self.device, self.config.model_size, sys.argv,
        )

        exit_reason = "clean"
        try:
            self._auto_enable_focus_lock()
            print_status(
                f"Loading Whisper model '{self.config.model_size}'... "
                "(first run downloads ~1-3 GB)",
                Fore.YELLOW,
            )
            self.transcriber.load_model(
                on_progress=lambda msg: print_status(msg, Fore.YELLOW)
            )
            print_status("Model ready!", Fore.GREEN)
            try:
                self._warmup_microphone()
            except Exception as e:
                self.log.exception("AUDIO_ERROR  | warmup failed: %s", e)
                print_status(f"Microphone warmup failed: {e}", Fore.RED)

            if self.screen is not None:
                self.screen.start()
            self.notifier.start()
            self.endpoint_monitor.start()

            print_banner(
                self.config,
                self.device,
                self._describe_input_device(self._input_device),
            )
            self.log.info(
                "READY        | voice=%s cmd=%s focus=%s video=%s shot=%s shot_edit=%s",
                self.config.hotkey,
                self.config.command_hotkey,
                self.config.focus_lock_hotkey,
                self.config.screen.video_hotkey if self.screen else "-",
                self.config.screen.screenshot_hotkey if self.screen else "-",
                self.config.screen.screenshot_edit_hotkey if self.screen else "-",
            )

            self.hotkey_mgr.start()
            print_status("Listening...", Fore.GREEN)

            try:
                self.hotkey_mgr.wait()
            except KeyboardInterrupt:
                exit_reason = "keyboard_interrupt"
            except Exception as e:
                exit_reason = f"exception: {type(e).__name__}: {e}"
                self.log.exception(
                    "FATAL        | hotkey manager wait() crashed"
                )
                # Re-raise after logging so the global excepthook also
                # captures it and the console shows the trace.
                raise
        except Exception as e:
            if exit_reason == "clean":
                exit_reason = f"exception: {type(e).__name__}: {e}"
                self.log.exception("FATAL        | run() crashed before hotkey loop")
            raise
        finally:
            print()
            print_status("Shutting down...", Fore.YELLOW)
            try:
                self.hotkey_mgr.stop()
            except Exception:
                self.log.exception("EXIT_ERROR   | hotkey_mgr.stop failed")
            try:
                self.inserter.shutdown()
            except Exception:
                self.log.exception("EXIT_ERROR   | inserter.shutdown failed")
            try:
                self.audio_recorder.close()
            except Exception:
                self.log.exception("EXIT_ERROR   | audio_recorder.close failed")
            if self.screen is not None:
                try:
                    self.screen.stop()
                except Exception:
                    self.log.exception("EXIT_ERROR   | screen.stop failed")
            try:
                self.endpoint_monitor.stop()
            except Exception:
                self.log.exception("EXIT_ERROR   | endpoint_monitor.stop failed")
            try:
                self.notifier.stop()
            except Exception:
                self.log.exception("EXIT_ERROR   | notifier.stop failed")
            # If user left focus-lock ON, restore Windows default so we
            # don't leave the system in a weird foreground-policy state.
            try:
                if focus_lock.is_locked():
                    focus_lock.restore_if_locked()
                    self.log.info(
                        "FOCUS_LOCK   | auto-restored on exit"
                    )
            except Exception:
                self.log.exception("EXIT_ERROR   | focus_lock.restore_if_locked failed")
            self.log.info("EXIT         | reason=%s", exit_reason)
            print_status(f"Bye! ({exit_reason})", Fore.CYAN)

    # ── Voice callbacks ───────────────────────────────────────────────
    def _on_voice_press(self) -> None:
        with self._lock:
            if self._processing or self._recording:
                return
            self._recording = True
            self._recording_mode = "voice"
        self.log.info("KEY          | voice hotkey pressed")
        self.inserter.capture_target_window()
        if not self._start_audio_for_mode("voice"):
            return

        if self.config.sound_feedback:
            voice_beep_start()

        print_status(f"{Fore.RED}● Recording...{Style.RESET_ALL}")

    def _on_voice_release(self) -> None:
        self.log.info("KEY          | voice hotkey released")
        with self._lock:
            if not self._recording or self._recording_mode != "voice":
                return
            self._recording = False
            self._recording_mode = None
            # Hide inside the lock — see _on_voice_press for why the
            # notifier message must be ordered with the state transition.
            self._hide_recording()

        if self.config.sound_feedback:
            voice_beep_stop()

        threading.Thread(target=self._finalize_voice, daemon=True).start()

    # ── Focus-lock callback ───────────────────────────────────────────
    def _on_focus_lock_toggle(self) -> None:
        self.log.info("KEY          | focus-lock hotkey tapped")
        try:
            new_state, before, after = focus_lock.toggle()
        except Exception:
            self.log.exception("FOCUS_ERROR  | toggle failed")
            print_status("Focus-lock toggle failed (see activity.log)", Fore.RED)
            self._notify(
                title="Focus Lock Failed",
                message="Could not toggle focus lock. See activity.log for details.",
                ok=False,
                subject_label="Feature",
                subject="focus-lock",
            )
            return
        if new_state:
            self.log.info(
                "FOCUS_LOCK   | ON  | prev_timeout=%dms new_timeout=%dms",
                before, after,
            )
            print_status(
                f"{Fore.GREEN}🔒 Focus lock ON{Style.RESET_ALL} "
                f"(was {before}ms → now {after}ms)",
            )
            self._notify(
                title="Focus Lock Enabled",
                message=f"Foreground lock timeout changed from {before}ms to {after}ms.",
                ok=True,
                subject_label="Feature",
                subject="focus-lock",
            )
        else:
            self.log.info(
                "FOCUS_LOCK   | OFF | prev_timeout=%dms restored=%dms",
                before, after,
            )
            print_status(
                f"{Fore.YELLOW}🔓 Focus lock OFF{Style.RESET_ALL} "
                f"(restored {after}ms)",
            )

    # ── Command callbacks ─────────────────────────────────────────────
            self._notify(
                title="Focus Lock Disabled",
                message=f"Foreground lock timeout restored from {before}ms to {after}ms.",
                ok=True,
                subject_label="Feature",
                subject="focus-lock",
            )

    def _on_command_press(self) -> None:
        with self._lock:
            if self._processing or self._recording:
                return
            self._recording = True
            self._recording_mode = "command"
        self.log.info("KEY          | command hotkey pressed")
        if not self._start_audio_for_mode("command"):
            return

        if self.config.sound_feedback:
            voice_beep_start()

        print_status(f"{Fore.MAGENTA}● Recording command...{Style.RESET_ALL}")

    def _on_command_release(self) -> None:
        self.log.info("KEY          | command hotkey released")
        with self._lock:
            if not self._recording or self._recording_mode != "command":
                return
            self._recording = False
            self._recording_mode = None
            # Hide inside the lock — see _on_voice_press for the rationale.
            self._hide_recording()

        if self.config.sound_feedback:
            voice_beep_stop()

        threading.Thread(target=self._finalize_command, daemon=True).start()

    def _finalize_command(self) -> None:
        with self._lock:
            self._processing = True
        try:
            audio = self.audio_recorder.stop()
            if audio is None:
                print_status("No audio captured.", Fore.YELLOW)
                self.log.info("CMD_EMPTY    | no audio captured")
                self._notify(
                    title="Command Failed",
                    message="No audio was captured for the command hotkey.",
                    ok=False,
                    subject_label="Command",
                    subject="voice-command",
                )
                return

            duration = len(audio) / self.config.sample_rate
            rms, peak = self._log_audio_levels("CMD", audio, duration)
            if duration < self.config.min_duration:
                print_status(f"Too short ({duration:.1f}s), skipped.", Fore.YELLOW)
                self.log.info(
                    "CMD_SKIP     | duration=%.2fs rms=%.6f peak=%.6f (below min)",
                    duration, rms, peak,
                )
                self._notify(
                    title="Command Failed",
                    message=f"Command recording was too short ({duration:.1f}s).",
                    ok=False,
                    subject_label="Command",
                    subject="voice-command",
                )
                return
            if self._is_silent_audio(rms, peak):
                print_status("Command recording is silent; check microphone input.", Fore.YELLOW)
                self.log.info(
                    "CMD_EMPTY    | silent audio rms=%.6f peak=%.6f",
                    rms, peak,
                )
                self._notify(
                    title="Command Failed",
                    message="The command recording was silent. Check the selected microphone input.",
                    ok=False,
                    subject_label="Command",
                    subject="voice-command",
                )
                return

            print_status(
                f"{Fore.YELLOW}◆ Transcribing command ({duration:.1f}s)...{Style.RESET_ALL}"
            )
            start = time.perf_counter()
            text = self.transcriber.transcribe(
                audio, language=self.config.command_language,
            )
            elapsed = time.perf_counter() - start

            if not text:
                print_status("Nothing recognized.", Fore.YELLOW)
                self.log.info(
                    "CMD_EMPTY    | nothing recognized duration=%.2fs rms=%.6f peak=%.6f",
                    duration, rms, peak,
                )
                self._notify(
                    title="Command Failed",
                    message="Speech was captured, but no command was recognized.",
                    ok=False,
                    subject_label="Command",
                    subject="voice-command",
                )
                return

            self.log.info(
                "CMD_TEXT     | duration=%.2fs elapsed=%.2fs rms=%.6f peak=%.6f lang=%s text=%r",
                duration, elapsed, rms, peak, self.config.command_language, text,
            )
            print_status(
                f'{Fore.CYAN}Heard:{Style.RESET_ALL} '
                f'"{Fore.WHITE}{text}{Style.RESET_ALL}"'
            )

            result = commands.dispatch(text)
            if result["matched"]:
                self.log.info(
                    "CMD_EXEC     | action=%s | %s",
                    result["action"], result["message"],
                )
                if result.get("ok", False):
                    print_status(
                        f"{Fore.GREEN}✓ {result['message']}{Style.RESET_ALL}"
                    )
                else:
                    print_status(
                        f"{Fore.YELLOW}? {result['message']}{Style.RESET_ALL}"
                    )
            else:
                self.log.info("CMD_UNKNOWN  | %s", result["message"])
                print_status(
                    f"{Fore.YELLOW}? {result['message']}{Style.RESET_ALL}"
                )
            self.notifier.show_command_result(
                spoken_text=text,
                command_id=result.get("command_id"),
                message=result["message"],
                ok=result.get("ok", False),
            )

        except Exception as e:
            print_status(f"Command error: {e}", Fore.RED)
            self.log.exception("CMD_ERROR    | finalize crashed: %s", e)
            if self.config.sound_feedback:
                voice_beep_error()
            self.notifier.show_command_result(
                spoken_text=text if "text" in locals() and text else "<none>",
                command_id=None,
                message=f"Command error: {e}",
                ok=False,
            )

        finally:
            with self._lock:
                self._processing = False

    def _finalize_voice(self) -> None:
        with self._lock:
            self._processing = True
        try:
            audio = self.audio_recorder.stop()
            if audio is None:
                print_status("No audio captured.", Fore.YELLOW)
                self.log.info("VOICE_EMPTY  | no audio captured")
                self._notify(
                    title="Voice Input Failed",
                    message="No audio was captured for voice input.",
                    ok=False,
                    subject_label="Action",
                    subject="voice-input",
                )
                return

            duration = len(audio) / self.config.sample_rate
            rms, peak = self._log_audio_levels("VOICE", audio, duration)
            if duration < self.config.min_duration:
                print_status(f"Too short ({duration:.1f}s), skipped.", Fore.YELLOW)
                self.log.info(
                    "VOICE_SKIP   | duration=%.2fs rms=%.6f peak=%.6f (below min)",
                    duration, rms, peak,
                )
                self._notify(
                    title="Voice Input Failed",
                    message=f"Voice recording was too short ({duration:.1f}s).",
                    ok=False,
                    subject_label="Action",
                    subject="voice-input",
                )
                return
            if self._is_silent_audio(rms, peak):
                print_status("Voice recording is silent; check microphone input.", Fore.YELLOW)
                self.log.info(
                    "VOICE_EMPTY  | silent audio rms=%.6f peak=%.6f",
                    rms, peak,
                )
                self._notify(
                    title="Voice Input Failed",
                    message="The voice recording was silent. Check the selected microphone input.",
                    ok=False,
                    subject_label="Action",
                    subject="voice-input",
                )
                return

            print_status(
                f"{Fore.YELLOW}◆ Transcribing ({duration:.1f}s)...{Style.RESET_ALL}"
            )
            start = time.perf_counter()
            text = self.transcriber.transcribe(audio)
            elapsed = time.perf_counter() - start

            if text:
                pasted = self.inserter.paste_now(text)
                print_status(
                    f'{Fore.GREEN}✓{Style.RESET_ALL} '
                    f'"{Fore.WHITE}{text}{Style.RESET_ALL}" '
                    f'({elapsed:.1f}s) — {"pasted & copied" if pasted else "copied"}',
                )
                self.log.info(
                    "VOICE_OK     | duration=%.2fs elapsed=%.2fs rms=%.6f peak=%.6f pasted=%s text=%r",
                    duration, elapsed, rms, peak, pasted, text,
                )
                self._notify(
                    title="Voice Input Ready",
                    message=(
                        "Text sent to the active window and copied to clipboard."
                        if pasted else "Text copied to clipboard; automatic paste failed."
                    ),
                    ok=True,
                    subject_label="Action",
                    subject="paste + clipboard",
                    detail=f"Heard: {self._shorten(text)}",
                )
            else:
                print_status("Nothing recognized.", Fore.YELLOW)
                self.log.info(
                    "VOICE_EMPTY  | nothing recognized duration=%.2fs rms=%.6f peak=%.6f",
                    duration, rms, peak,
                )
                self._notify(
                    title="Voice Input Failed",
                    message="Speech was captured, but nothing was recognized.",
                    ok=False,
                    subject_label="Action",
                    subject="voice-input",
                )

        except Exception as e:
            print_status(f"Transcription error: {e}", Fore.RED)
            self.log.exception("VOICE_ERROR  | finalize crashed: %s", e)
            if self.config.sound_feedback:
                voice_beep_error()
            self._notify(
                title="Voice Input Failed",
                message=f"Voice processing failed: {e}",
                ok=False,
                subject_label="Action",
                subject="voice-input",
            )

        finally:
            with self._lock:
                self._processing = False

# ── Entry point ─────────────────────────────────────────────────────────────
def print_input_devices(config: Config) -> None:
    selected = normalize_device_ref(config.input_device)
    selected_name = str(selected).lower() if isinstance(selected, str) else None
    devices = list_input_devices()

    print("Available microphone input devices:")
    if not devices:
        print("  No input devices reported by PortAudio/sounddevice.")
        return

    print("  idx  default  channels  default_sr  host api        name")
    for device in devices:
        is_selected = (
            selected == device.index
            or (
                selected_name is not None
                and selected_name in device.name.lower()
            )
        )
        marker = "* " if device.is_default else "  "
        if is_selected:
            marker = "> "
        print(
            f"{marker}{device.index:>3}  "
            f"{'yes' if device.is_default else 'no ':>7}  "
            f"{device.max_input_channels:>8}  "
            f"{device.default_samplerate:>10}  "
            f"{device.hostapi[:14]:<14}  "
            f"{device.name}"
        )

    print()
    print("Set config.yaml input_device to an index above, a device name substring, or null.")
    print("A missing or busy device is not fatal: the app falls back to the system")
    print("default and then to any working microphone. Pick one at runtime from the")
    print("tray's Microphone menu.")
    print("Use input_sample_rate: auto unless a device needs a fixed capture rate.")


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Whisper Voice Input + Screen Capture"
    )
    parser.add_argument(
        "--config", default="config.yaml",
        help="Path to configuration file (default: config.yaml)",
    )
    parser.add_argument(
        "--list-input-devices",
        "--list-microphones",
        action="store_true",
        help="List available microphone input devices and exit.",
    )
    parser.add_argument(
        "--trigger", nargs="+", metavar=("NAME", "ACTION"),
        help=(
            "Linux only: send a hotkey trigger to the running daemon over "
            "the IPC socket, then exit. ACTION is press|release|tap (default: "
            "tap). The compositor (e.g. Hyprland) binds each key to this "
            "subcommand — see README.md."
        ),
    )
    args = parser.parse_args()

    if args.trigger is not None:
        from app.platform.linux_ipc import trigger_cli
        sys.exit(trigger_cli(args.trigger))

    config = Config.load(args.config)
    if args.list_input_devices:
        print_input_devices(config)
        return

    app = App(config)
    install_exception_hooks(app.log)
    try:
        app.run()
    except KeyboardInterrupt:
        # Already logged inside App.run()'s finally.
        pass
    except Exception:
        # Already logged with trace; sys.excepthook will re-emit to stderr
        # so the user sees why the process exited.
        raise


if __name__ == "__main__":
    main()
