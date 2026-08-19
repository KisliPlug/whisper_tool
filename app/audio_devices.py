"""Microphone enumeration and selection.

PortAudio exposes the same physical microphone once per host API on
Windows, and its device indexes reshuffle whenever a Bluetooth headset
connects or disconnects. Every part of the app that turns a user-facing
microphone reference -- a name substring like ``"HP 320"``, a numeric
index, or "follow the system default" -- into a concrete PortAudio index
goes through this module.
"""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass

import sounddevice as sd


# Host APIs in order of preference when a name matches several endpoints
# (the same mic appears once per host API). Anything unlisted -- WDM-KS in
# particular -- ranks last: it rejects sounddevice's streams on some
# machines.
HOSTAPI_PREFERENCE = ("MME", "Windows DirectSound", "Windows WASAPI")

# Upper bound on devices the recorder may try before giving up. Keeps a
# dead microphone from spending the caller's whole start timeout walking
# twenty PortAudio endpoints.
MAX_CANDIDATES = 4


@dataclass(frozen=True)
class InputDevice:
    """One PortAudio capture endpoint."""

    index: int
    name: str
    hostapi: str
    max_input_channels: int
    default_samplerate: int
    is_default: bool

    @property
    def label(self) -> str:
        """Single-line description for menus and the recording indicator."""
        if not self.hostapi:
            return self.name
        return f"{self.name} · {self.hostapi}"


def normalize_name(name: object) -> str:
    """Collapse whitespace so multi-line WDM-KS names stay matchable."""
    return " ".join(str(name).split())


def normalize_device_ref(device: str | int | None) -> str | int | None:
    """Normalize a configured/overridden device reference.

    Returns an int index, a name substring, or None for "system default".
    """
    if device is None:
        return None
    if isinstance(device, int):
        return device
    value = normalize_name(device)
    if not value or value.lower() in {"default", "none", "null", "auto"}:
        return None
    if value.lstrip("-").isdigit():
        return int(value)
    return value


def list_input_devices() -> list[InputDevice]:
    """Every capture endpoint PortAudio reports, in index order."""
    devices = list(sd.query_devices())
    hostapis = [normalize_name(api.get("name", "")) for api in sd.query_hostapis()]
    default_index = _default_input_index()
    rows: list[InputDevice] = []

    for index, info in enumerate(devices):
        channels = int(info.get("max_input_channels", 0))
        if channels <= 0:
            continue
        rows.append(InputDevice(
            index=index,
            name=normalize_name(info.get("name", "")),
            hostapi=_hostapi_name(hostapis, int(info.get("hostapi", -1))),
            max_input_channels=channels,
            default_samplerate=int(info.get("default_samplerate", 0) or 0),
            is_default=index == default_index,
        ))

    return rows


def match_input_devices(
    device: str | int | None,
    pool: list[InputDevice] | None = None,
) -> list[InputDevice]:
    """Devices matching a reference, best host API first (empty if none)."""
    devices = list_input_devices() if pool is None else list(pool)
    ref = normalize_device_ref(device)
    if ref is None:
        return []
    if isinstance(ref, int):
        return [item for item in devices if item.index == ref]
    needle = ref.lower()
    return _by_preference([
        item for item in devices if needle in item.name.lower()
    ])


def input_device_candidates(
    device: str | int | None,
    pool: list[InputDevice] | None = None,
    limit: int = MAX_CANDIDATES,
) -> list[InputDevice]:
    """Devices to try, best first: requested, then default, then any.

    A microphone that vanished or is held by another app must not break
    dictation, so the requested device is only the head of a fallback
    chain that ends with "any capture endpoint that opens".
    """
    devices = list_input_devices() if pool is None else list(pool)
    ordered: list[InputDevice] = []
    seen: set[int] = set()

    for bucket in (
        match_input_devices(device, devices),
        [item for item in devices if item.is_default],
        _by_preference(devices),
    ):
        for item in bucket:
            if item.index in seen:
                continue
            seen.add(item.index)
            ordered.append(item)

    if limit > 0:
        return ordered[:limit]
    return ordered


def _default_input_index() -> int | None:
    try:
        default_input, _ = sd.default.device
        index = int(default_input)
    except Exception:
        return None
    return index if index >= 0 else None


def _hostapi_name(hostapis: list[str], index: int) -> str:
    if 0 <= index < len(hostapis):
        return hostapis[index]
    return ""


def _preference_rank(device: InputDevice) -> int:
    try:
        return HOSTAPI_PREFERENCE.index(device.hostapi)
    except ValueError:
        return len(HOSTAPI_PREFERENCE)


def _by_preference(devices: list[InputDevice]) -> list[InputDevice]:
    return sorted(devices, key=lambda item: (_preference_rank(item), item.index))


def _print_json() -> int:
    """Dump the input devices as JSON for the tray microphone menu.

    Kept out of ``main.py`` on purpose: the tray builds this menu on every
    open, and importing faster-whisper would add seconds to that.
    """
    payload = [
        dict(asdict(device), label=device.label)
        for device in list_input_devices()
    ]
    # ASCII-escaped on purpose: device names are localized, and the tray
    # reads this through a pipe whose encoding depends on the console
    # codepage. Escapes survive every codepage; raw UTF-8 does not.
    print(json.dumps(payload))
    return 0


if __name__ == "__main__":
    raise SystemExit(_print_json())
