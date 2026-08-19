"""Tests for the recorder's microphone fallback chain."""

import logging

import pytest

from app import recorder as recorder_module
from app.audio_devices import InputDevice
from app.recorder import AudioRecorder


def make_device(index: int, name: str, hostapi: str = "MME") -> InputDevice:
    return InputDevice(
        index=index,
        name=name,
        hostapi=hostapi,
        max_input_channels=2,
        default_samplerate=48000,
        is_default=False,
    )


CHAIN = [
    make_device(3, "Mic (HP 320 FHD Webcam)"),
    make_device(1, "Mic (Realtek USB Audio)"),
    make_device(0, "Microsoft Sound Mapper - Input"),
]


class FakeStream:
    """Minimal stand-in for sounddevice.InputStream."""

    def __init__(self, factory, index: int):
        self._factory = factory
        self.index = index
        self.active = False

    def start(self) -> None:
        if self.index in self._factory.failing:
            raise OSError(f"device {self.index} is busy")
        self.active = True
        self._factory.started.append(self.index)

    def stop(self) -> None:
        self.active = False

    def close(self) -> None:
        self.active = False
        self._factory.closed.append(self.index)


class FakeStreamFactory:
    """Opens every device except the indexes it is told to fail."""

    def __init__(self, *failing: int):
        self.failing = set(failing)
        self.requested: list[int] = []
        self.started: list[int] = []
        self.closed: list[int] = []

    def __call__(self, **kwargs) -> FakeStream:
        index = int(kwargs["device"])
        self.requested.append(index)
        return FakeStream(self, index)


@pytest.fixture
def streams(monkeypatch):
    def install(factory: FakeStreamFactory, chain=CHAIN) -> FakeStreamFactory:
        monkeypatch.setattr(recorder_module.sd, "InputStream", factory)
        monkeypatch.setattr(
            recorder_module, "input_device_candidates", lambda device: list(chain),
        )
        return factory

    return install


def make_recorder(**kwargs) -> AudioRecorder:
    return AudioRecorder(device="HP 320", **kwargs)


def test_opens_the_requested_microphone_first(streams):
    factory = streams(FakeStreamFactory())
    recorder = make_recorder()

    recorder.start()

    assert factory.started == [3]
    assert recorder.active_device is not None
    assert recorder.active_device.index == 3


def test_falls_back_when_the_requested_microphone_is_busy(streams, caplog):
    """Regression: a busy or missing microphone must not fail the hotkey."""
    factory = streams(FakeStreamFactory(3))
    log = logging.getLogger("test_recorder_fallback")
    recorder = make_recorder(log=log)

    with caplog.at_level(logging.WARNING, logger=log.name):
        recorder.start()

    assert factory.requested == [3, 1]
    assert factory.started == [1]
    assert recorder.active_device_label == "Mic (Realtek USB Audio) · MME"
    assert "did not open" in caplog.text


def test_a_failed_candidate_is_closed(streams):
    factory = streams(FakeStreamFactory(3, 1))
    make_recorder().start()

    assert factory.closed == [3, 1]


def test_the_last_error_surfaces_when_every_candidate_fails(streams):
    streams(FakeStreamFactory(3, 1, 0))
    recorder = make_recorder()

    with pytest.raises(OSError, match="device 0 is busy"):
        recorder.start()

    assert recorder.active_device is None


def test_no_microphones_at_all_is_reported_clearly(streams):
    streams(FakeStreamFactory(), chain=[])

    with pytest.raises(RuntimeError, match="no microphone input devices"):
        make_recorder().start()


def test_label_before_the_first_open_names_the_request(streams):
    streams(FakeStreamFactory())
    assert make_recorder().active_device_label == "HP 320"
    assert AudioRecorder().active_device_label == "system default"


def test_switching_device_reopens_on_the_next_start(streams):
    factory = streams(FakeStreamFactory())
    recorder = make_recorder()
    recorder.start()
    recorder.stop()

    recorder.set_device("Realtek")

    assert recorder.active_device is None
    assert recorder.active_device_label == "Realtek"
    assert factory.closed == [3]

    recorder.start()
    assert factory.started == [3, 3]


def test_describe_input_reports_the_live_device(streams):
    streams(FakeStreamFactory(3))
    recorder = make_recorder(sample_rate=16000)
    recorder.start()

    description = recorder.describe_input()

    assert "Mic (Realtek USB Audio)" in description
    assert "capture_sr=48000" in description
    assert "output_sr=16000" in description
