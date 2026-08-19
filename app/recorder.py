"""Audio recorder using sounddevice -- captures microphone input."""

import logging
import threading
from collections import deque

import numpy as np
import sounddevice as sd

from app.audio_devices import (
    InputDevice,
    input_device_candidates,
    normalize_device_ref,
)


class AudioRecorder:
    """Records audio from a microphone, falling back when one is unusable.

    The configured device is only the head of a candidate chain (see
    :func:`app.audio_devices.input_device_candidates`); if it is gone or
    busy, the recorder opens the system default or any other capture
    endpoint instead of failing. :attr:`active_device_label` reports which
    one is actually live.

    Usage:
        recorder = AudioRecorder(sample_rate=16000)
        recorder.start()
        # ... user speaks ...
        audio = recorder.stop()  # Returns numpy array (float32, mono)
    """

    def __init__(
        self,
        sample_rate: int = 16000,
        device: str | int | None = None,
        input_sample_rate: int | str | None = "auto",
        keepalive_ms: int = 0,
        log: logging.Logger | None = None,
    ):
        self.sample_rate = int(sample_rate)
        self.device = normalize_device_ref(device)
        self.input_sample_rate = input_sample_rate
        self.keepalive_ms = max(0, int(keepalive_ms))
        self._log = log
        self._chunks: deque[np.ndarray] = deque()
        self._stream: sd.InputStream | None = None
        self._stream_sample_rate: int | None = None
        self._active_device: InputDevice | None = None
        self._recording = False
        self._lock = threading.Lock()
        self._close_timer: threading.Timer | None = None
        # Most recent RMS amplitude from the input callback. Read lock-free
        # by the recording indicator UI; the GIL keeps the float write atomic.
        self._current_level: float = 0.0

    def _emit_log(self, level: int, message: str, *args: object) -> None:
        """Log without ever letting a logging failure break capture."""
        if self._log is None:
            return
        try:
            self._log.log(level, message, *args)
        except Exception:
            pass

    def _audio_callback(
        self, indata: np.ndarray, frames: int, time_info, status
    ) -> None:
        """Called by sounddevice for each audio chunk."""
        if status:
            self._emit_log(logging.WARNING, "AUDIO_STATUS | %s", status)
        if self._recording:
            self._chunks.append(indata.copy())
            if indata.size:
                try:
                    self._current_level = float(
                        np.sqrt(np.mean(indata.astype(np.float32) ** 2))
                    )
                except Exception:
                    self._current_level = 0.0

    def _cancel_close_timer_locked(self) -> None:
        if self._close_timer is None:
            return
        self._close_timer.cancel()
        self._close_timer = None

    def _close_stream_locked(self) -> None:
        stream = self._stream
        if stream is None:
            return
        try:
            try:
                if bool(getattr(stream, "active", False)):
                    stream.stop()
            except Exception as e:
                self._emit_log(
                    logging.WARNING, "AUDIO_WARN   | stream stop failed: %s", e,
                )
        finally:
            try:
                stream.close()
            except Exception as e:
                self._emit_log(
                    logging.WARNING, "AUDIO_WARN   | stream close failed: %s", e,
                )
            finally:
                self._stream = None
                self._stream_sample_rate = None

    def _schedule_close_locked(self) -> None:
        self._cancel_close_timer_locked()
        if self.keepalive_ms <= 0:
            self._close_stream_locked()
            return
        self._close_timer = threading.Timer(
            self.keepalive_ms / 1000.0,
            self._close_if_idle,
        )
        self._close_timer.daemon = True
        self._close_timer.start()

    def _close_if_idle(self) -> None:
        with self._lock:
            self._close_timer = None
            if self._recording:
                return
            self._close_stream_locked()

    def _ensure_stream_locked(self) -> None:
        if self._stream is not None:
            if bool(getattr(self._stream, "active", True)):
                return
            self._close_stream_locked()
        self._open_first_working_locked(input_device_candidates(self.device))

    def _open_first_working_locked(self, candidates: list[InputDevice]) -> None:
        """Open the first candidate that accepts a stream."""
        last_error: Exception | None = None
        for position, candidate in enumerate(candidates):
            try:
                stream, stream_sample_rate = self._open_stream(candidate)
            except Exception as e:
                last_error = e
                self._emit_log(
                    logging.WARNING,
                    "AUDIO_WARN   | input [%d] %s did not open: %s",
                    candidate.index, candidate.label, e,
                )
                continue
            self._stream = stream
            self._stream_sample_rate = stream_sample_rate
            self._active_device = candidate
            self._emit_log(
                logging.WARNING if position else logging.INFO,
                "AUDIO_INPUT  | opened input [%d] %s (candidate %d/%d for %r)",
                candidate.index, candidate.label,
                position + 1, len(candidates), self.device,
            )
            return

        if last_error is None:
            raise RuntimeError("no microphone input devices are available")
        raise last_error

    def _open_stream(self, device: InputDevice) -> tuple[sd.InputStream, int]:
        stream_sample_rate = self._resolve_input_sample_rate(device)
        stream = sd.InputStream(
            device=device.index,
            samplerate=stream_sample_rate,
            channels=1,
            dtype="float32",
            callback=self._audio_callback,
            blocksize=1024,
        )
        try:
            stream.start()
        except Exception:
            try:
                stream.close()
            except Exception:
                pass
            raise
        return stream, stream_sample_rate

    def _configured_input_sample_rate(self) -> int | None:
        """Explicit capture rate from config, or None when set to auto."""
        if self.input_sample_rate is None:
            return None
        value = str(self.input_sample_rate).strip().lower()
        if not value or value in {"auto", "default"}:
            return None
        rate = int(float(value))
        if rate <= 0:
            raise ValueError("input_sample_rate must be positive or auto")
        return rate

    def _resolve_input_sample_rate(self, device: InputDevice | None = None) -> int:
        configured = self._configured_input_sample_rate()
        if configured is not None:
            return configured
        if device is None:
            device = self._active_device
        if device is not None and device.default_samplerate > 0:
            return device.default_samplerate
        return self.sample_rate

    def _convert_to_output_rate(
        self,
        audio: np.ndarray,
        source_sample_rate: int,
    ) -> np.ndarray:
        audio = audio.astype(np.float32, copy=False).flatten()
        if source_sample_rate == self.sample_rate or audio.size < 2:
            return audio

        target_size = max(
            1,
            int(round(audio.size * self.sample_rate / source_sample_rate)),
        )
        old_positions = np.linspace(0.0, audio.size - 1, num=audio.size)
        new_positions = np.linspace(0.0, audio.size - 1, num=target_size)
        return np.interp(new_positions, old_positions, audio).astype(np.float32)

    def start(self) -> None:
        """Start recording from the configured microphone."""
        with self._lock:
            if self._recording:
                return
            self._cancel_close_timer_locked()
            self._ensure_stream_locked()
            self._chunks.clear()
            self._current_level = 0.0
            self._recording = True

    def warmup(self) -> None:
        """Open the microphone once so Bluetooth headsets wake up before first use."""
        with self._lock:
            self._cancel_close_timer_locked()
            self._ensure_stream_locked()
            if not self._recording:
                self._schedule_close_locked()

    def set_device(self, device: str | int | None) -> None:
        """Point the recorder at another microphone.

        Closes the current stream so the next start/warmup opens the new
        device. Must not be called while recording.
        """
        normalized = normalize_device_ref(device)
        with self._lock:
            if normalized == self.device and self._stream is not None:
                return
            self.device = normalized
            self._cancel_close_timer_locked()
            self._close_stream_locked()
            self._active_device = None

    def stop(self) -> np.ndarray | None:
        """Stop recording and return the captured audio as a float32 numpy array.

        Returns None if no audio was captured.
        """
        with self._lock:
            self._recording = False
            source_sample_rate = self._stream_sample_rate or self.sample_rate
            if self._stream is not None:
                self._schedule_close_locked()

            if not self._chunks:
                self._current_level = 0.0
                return None

            audio = np.concatenate(list(self._chunks), axis=0).flatten()
            self._chunks.clear()
            self._current_level = 0.0
            return self._convert_to_output_rate(audio, source_sample_rate)

    def close(self) -> None:
        with self._lock:
            self._recording = False
            self._chunks.clear()
            self._current_level = 0.0
            self._cancel_close_timer_locked()
            self._close_stream_locked()

    @property
    def active_device(self) -> InputDevice | None:
        """Microphone most recently opened, or None before the first open."""
        return self._active_device

    @property
    def active_device_label(self) -> str:
        """Short microphone name for the recording indicator."""
        device = self._active_device
        if device is not None:
            return device.label
        if self.device is None:
            return "system default"
        return str(self.device)

    def describe_input(self) -> str:
        """Verbose active-input description for the activity log."""
        device = self._active_device
        if device is None:
            return self.active_device_label
        capture_rate = self._stream_sample_rate or self._resolve_input_sample_rate(device)
        return (
            f"{device.label} | in={device.max_input_channels} "
            f"default_sr={device.default_samplerate} "
            f"capture_sr={capture_rate} output_sr={self.sample_rate}"
        )

    @property
    def is_recording(self) -> bool:
        return self._recording

    @property
    def current_level(self) -> float:
        """Latest RMS amplitude from the input callback (0.0 when idle).

        Safe to read from any thread; updated by `_audio_callback` only.
        """
        return self._current_level if self._recording else 0.0

    def duration(self) -> float:
        """Approximate duration of currently captured audio in seconds."""
        total_samples = sum(chunk.shape[0] for chunk in self._chunks)
        sample_rate = self._stream_sample_rate or self.sample_rate
        return total_samples / sample_rate

    def get_snapshot(self) -> np.ndarray | None:
        """Get a copy of all recorded audio so far WITHOUT stopping.

        Returns None if no audio captured yet.
        """
        with self._lock:
            if not self._chunks:
                return None
            source_sample_rate = self._stream_sample_rate or self.sample_rate
            audio = np.concatenate(list(self._chunks), axis=0).flatten()
            return self._convert_to_output_rate(audio, source_sample_rate)


def audio_levels(audio: np.ndarray) -> tuple[float, float]:
    """Return (rms, peak) for a mono float audio buffer."""
    data = np.asarray(audio, dtype=np.float32).reshape(-1)
    if data.size <= 0:
        return 0.0, 0.0
    data = data[np.isfinite(data)]
    if data.size <= 0:
        return 0.0, 0.0
    rms = float(np.sqrt(np.mean(data ** 2)))
    peak = float(np.max(np.abs(data)))
    return rms, peak
