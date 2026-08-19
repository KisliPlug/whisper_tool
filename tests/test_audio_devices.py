"""Tests for microphone enumeration and selection.

The pool fixtures below mirror the real machine that reported
"Multiple input devices found for 'HP 320'": PortAudio lists the same
physical microphone once per host API.
"""

import pytest

from app.audio_devices import (
    InputDevice,
    input_device_candidates,
    match_input_devices,
    normalize_device_ref,
    normalize_name,
)


def make_device(
    index: int,
    name: str,
    hostapi: str,
    is_default: bool = False,
) -> InputDevice:
    return InputDevice(
        index=index,
        name=name,
        hostapi=hostapi,
        max_input_channels=2,
        default_samplerate=48000,
        is_default=is_default,
    )


WEBCAM = "Mic (HP 320 FHD Webcam)"

POOL = [
    make_device(0, "Microsoft Sound Mapper - Input", "MME"),
    make_device(1, "Mic (Realtek USB Audio)", "MME", is_default=True),
    make_device(3, WEBCAM, "MME"),
    make_device(10, WEBCAM, "Windows DirectSound"),
    make_device(17, WEBCAM, "Windows WASAPI"),
    make_device(34, WEBCAM, "Windows WDM-KS"),
]


def indexes(devices: list[InputDevice]) -> list[int]:
    return [device.index for device in devices]


def test_ambiguous_name_matches_every_host_api_best_first():
    """Regression: an ambiguous name must resolve, not raise."""
    assert indexes(match_input_devices("HP 320", POOL)) == [3, 10, 17, 34]


def test_unlisted_host_api_ranks_last():
    pool = [
        make_device(5, WEBCAM, "Windows WDM-KS"),
        make_device(6, WEBCAM, "Windows DirectSound"),
    ]
    assert indexes(match_input_devices("webcam", pool)) == [6, 5]


def test_numeric_reference_matches_that_index_only():
    assert indexes(match_input_devices(17, POOL)) == [17]


def test_unknown_index_matches_nothing():
    assert match_input_devices(99, POOL) == []


def test_candidates_lead_with_the_requested_device():
    assert indexes(input_device_candidates("HP 320", POOL)) == [3, 10, 17, 34]


def test_unknown_name_falls_back_to_default_then_any():
    """A vanished microphone must not break dictation."""
    chain = input_device_candidates("headset that left", POOL)
    assert chain[0].index == 1
    assert chain[0].is_default
    assert indexes(chain) == [1, 0, 3, 10]


def test_no_reference_starts_at_the_system_default():
    assert indexes(input_device_candidates(None, POOL))[0] == 1


def test_candidates_are_deduped():
    chain = input_device_candidates(1, POOL)
    assert len(indexes(chain)) == len(set(indexes(chain)))
    assert chain[0].index == 1


def test_candidates_respect_the_limit():
    assert len(input_device_candidates("HP 320", POOL, limit=2)) == 2


def test_zero_limit_keeps_the_whole_chain():
    assert len(input_device_candidates("HP 320", POOL, limit=0)) == len(POOL)


def test_empty_pool_yields_no_candidates():
    assert input_device_candidates("HP 320", []) == []


def test_label_names_the_host_api():
    assert make_device(3, WEBCAM, "MME").label == f"{WEBCAM} · MME"


def test_label_without_host_api_is_just_the_name():
    assert make_device(3, WEBCAM, "").label == WEBCAM


def test_normalize_name_collapses_multiline_wdmks_names():
    """WDM-KS Bluetooth names arrive wrapped over several lines."""
    raw = "Mic (@System32\\drivers\\bthhfenum.sys,#2;\n  Hands-Free (Buds))"
    normalized = normalize_name(raw)
    assert "\n" in raw and "\n" not in normalized
    assert "  " not in normalized


def test_matching_ignores_wrapped_whitespace():
    pool = [make_device(2, normalize_name("Head\nset  mic"), "MME")]
    assert indexes(match_input_devices("Head set", pool)) == [2]


@pytest.mark.parametrize(
    "value, expected",
    [
        (None, None),
        ("", None),
        ("   ", None),
        ("default", None),
        ("Default", None),
        ("none", None),
        ("null", None),
        ("auto", None),
        (7, 7),
        ("7", 7),
        (" 12 ", 12),
        ("HP 320", "HP 320"),
        ("  HP\t320 ", "HP 320"),
    ],
)
def test_normalize_device_ref(value: str | int | None, expected: str | int | None):
    assert normalize_device_ref(value) == expected
