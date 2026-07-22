"""Background HTTP endpoint health checks."""

from __future__ import annotations

import json
import threading
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any


ALLOWED_INTERVAL_MINUTES = {3, 5, 10}


@dataclass(frozen=True)
class Endpoint:
    name: str
    url: str
    interval_minutes: int


@dataclass(frozen=True)
class EndpointMonitorConfig:
    enabled: bool
    timeout_seconds: float
    endpoints: tuple[Endpoint, ...]


class EndpointMonitor:
    def __init__(self, config_path: str | Path, notifier, log) -> None:
        self.config_path = Path(config_path).expanduser()
        self.notifier = notifier
        self.log = log
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self._next_due: dict[str, float] = {}

    def start(self) -> None:
        if self._thread is not None and self._thread.is_alive():
            return
        self._stop.clear()
        self._thread = threading.Thread(
            target=self._run,
            name="endpoint-monitor",
            daemon=True,
        )
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=5.0)

    def _run(self) -> None:
        self.log.info("ENDPOINTS    | monitor started config=%s", self.config_path)
        try:
            while not self._stop.is_set():
                try:
                    config = self._load_config()
                    if config.enabled:
                        self._check_due(config)
                except Exception:
                    self.log.exception("ENDPOINTS    | monitor loop failed")
                self._stop.wait(1.0)
        finally:
            self.log.info("ENDPOINTS    | monitor stopped")

    def _load_config(self) -> EndpointMonitorConfig:
        if not self.config_path.exists():
            return EndpointMonitorConfig(
                enabled=False,
                timeout_seconds=8.0,
                endpoints=(),
            )

        with self.config_path.open("r", encoding="utf-8") as f:
            raw = json.load(f) or {}

        enabled = bool(raw.get("enabled", False))
        timeout_seconds = max(1.0, float(raw.get("request_timeout_seconds", 8.0)))
        default_interval = _valid_interval(raw.get("default_interval_minutes"), 5)
        endpoints: list[Endpoint] = []

        for item in raw.get("endpoints", []):
            endpoint = _parse_endpoint(item, default_interval, self.log)
            if endpoint is not None:
                endpoints.append(endpoint)

        return EndpointMonitorConfig(
            enabled=enabled,
            timeout_seconds=timeout_seconds,
            endpoints=tuple(endpoints),
        )

    def _check_due(self, config: EndpointMonitorConfig) -> None:
        now = time.monotonic()
        active_keys = set()
        for endpoint in config.endpoints:
            key = _endpoint_key(endpoint)
            active_keys.add(key)
            due = self._next_due.get(key, 0.0)
            if now < due:
                continue

            self._next_due[key] = now + endpoint.interval_minutes * 60
            self._check_endpoint(endpoint, config.timeout_seconds)

        stale_keys = set(self._next_due) - active_keys
        for key in stale_keys:
            self._next_due.pop(key, None)

    def _check_endpoint(self, endpoint: Endpoint, timeout_seconds: float) -> None:
        started = time.perf_counter()
        ok, status, detail = _request_status(endpoint.url, timeout_seconds)
        elapsed_ms = int((time.perf_counter() - started) * 1000)

        if ok:
            self.log.info(
                "ENDPOINT_OK  | name=%s status=%s elapsed_ms=%d url=%s",
                endpoint.name,
                status,
                elapsed_ms,
                endpoint.url,
            )
            return

        self.log.warning(
            "ENDPOINT_BAD | name=%s status=%s elapsed_ms=%d url=%s detail=%s",
            endpoint.name,
            status,
            elapsed_ms,
            endpoint.url,
            detail,
        )
        message = (
            "No response from endpoint."
            if status is None
            else f"Expected HTTP 200, got {detail}."
        )
        self.notifier.show_event(
            title="Endpoint Check Failed",
            message=message,
            ok=False,
            subject_label="Endpoint",
            subject=endpoint.name,
            detail=endpoint.url,
            ttl_ms=8000,
        )


def _request_status(url: str, timeout_seconds: float) -> tuple[bool, int | None, str]:
    request = urllib.request.Request(
        url,
        method="GET",
        headers={"User-Agent": "whisper-endpoint-monitor/1.0"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout_seconds) as response:
            status = int(response.status)
            return status == 200, status, f"HTTP {status}"
    except urllib.error.HTTPError as e:
        return False, int(e.code), f"HTTP {e.code}"
    except Exception as e:
        return False, None, f"{type(e).__name__}: {e}"


def _parse_endpoint(
    item: Any,
    default_interval: int,
    log,
) -> Endpoint | None:
    if not isinstance(item, dict):
        log.warning("ENDPOINTS    | ignored non-object endpoint entry: %r", item)
        return None
    if item.get("enabled", True) is False:
        return None

    url = str(item.get("url", "")).strip()
    if not url:
        log.warning("ENDPOINTS    | ignored endpoint without url: %r", item)
        return None
    if not url.lower().startswith(("http://", "https://")):
        log.warning("ENDPOINTS    | ignored endpoint with unsupported url: %s", url)
        return None

    name = str(item.get("name") or url).strip()
    interval = _valid_interval(item.get("interval_minutes"), default_interval)
    return Endpoint(name=name, url=url, interval_minutes=interval)


def _valid_interval(value: Any, fallback: int) -> int:
    try:
        interval = int(value)
    except (TypeError, ValueError):
        interval = fallback
    return interval if interval in ALLOWED_INTERVAL_MINUTES else fallback


def _endpoint_key(endpoint: Endpoint) -> str:
    return f"{endpoint.name}\n{endpoint.url}"
