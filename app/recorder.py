"""Audio recorder using sounddevice -- captures microphone input."""

import logging
import threading
from collections import deque

import numpy as np
import sounddevice as sd


class AudioRecorder:
    """Records audio from the default microphone.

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
        self._recording = False
        self._lock = threading.Lock()
        self._close_timer: threading.Timer | None = None
        # Most recent RMS amplitude from the input callback. Read lock-free
        # by the recording indicator UI; the GIL keeps the float write atomic.
        self._current_level: float = 0.0

    def _audio_callback(
        self, indata: np.ndarray, frames: int, time_info, status
    ) -> None:
        """Called by sounddevice for each audio chunk."""
        if status:
            if self._log is not None:
                try:
                    self._log.warning("AUDIO_STATUS | %s", status)
                except Exception:
                    pass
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
                if self._log is not None:
                    try:
                        self._log.warning("AUDIO_WARN   | stream stop failed: %s", e)
                    except Exception:
                        pass
        finally:
            try:
                stream.close()
            except Exception as e:
                if self._log is not None:
                    try:
                        self._log.warning("AUDIO_WARN   | stream close failed: %s", e)
                    except Exception:
                        pass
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
        stream_sample_rate = self._resolve_input_sample_rate()
        stream = sd.InputStream(
            device=self.device,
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
            self._stream = None
            self._stream_sample_rate = None
            raise
        self._stream = stream
        self._stream_sample_rate = stream_sample_rate

    def _resolve_input_sample_rate(self) -> int:
        if self.input_sample_rate is not None:
            value = str(self.input_sample_rate).strip().lower()
            if value and value not in {"auto", "default"}:
                rate = int(float(value))
                if rate <= 0:
                    raise ValueError("input_sample_rate must be positive or auto")
                return rate

        try:
            info = sd.query_devices(self.device, "input")
            default_rate = info.get("default_samplerate")
            if default_rate:
                return int(default_rate)
        except Exception:
            pass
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

    def describe_input(self) -> str:
        try:
            device_ref = self.device
            if device_ref is None:
                default_input, _ = sd.default.device
                device_ref = default_input
            info = sd.query_devices(device_ref, "input")
            capture_rate = self._stream_sample_rate or self._resolve_input_sample_rate()
            return (
                f"{info['name']} | in={info['max_input_channels']} "
                f"default_sr={int(info['default_samplerate'])} "
                f"capture_sr={capture_rate} output_sr={self.sample_rate}"
            )
        except Exception:
            if self.device is None:
                return "<default input>"
            return str(self.device)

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


def normalize_device_ref(device: str | int | None) -> str | int | None:
    """Normalize config values before passing them to sounddevice."""
    if device is None:
        return None
    if isinstance(device, int):
        return device
    value = str(device).strip()
    if not value or value.lower() in {"default", "none", "null"}:
        return None
    if value.lstrip("-").isdigit():
        return int(value)
    return value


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


def list_input_devices() -> list[dict[str, object]]:
    devices = sd.query_devices()
    hostapis = sd.query_hostapis()
    default_input, _ = sd.default.device
    rows: list[dict[str, object]] = []

    for index, info in enumerate(devices):
        if int(info.get("max_input_channels", 0)) <= 0:
            continue
        hostapi_index = int(info.get("hostapi", -1))
        hostapi = ""
        if 0 <= hostapi_index < len(hostapis):
            hostapi = str(hostapis[hostapi_index].get("name", ""))
        rows.append({
            "index": index,
            "name": info.get("name", ""),
            "hostapi": hostapi,
            "max_input_channels": int(info.get("max_input_channels", 0)),
            "default_samplerate": int(info.get("default_samplerate", 0)),
            "is_default": index == default_input,
        })

    return rows
