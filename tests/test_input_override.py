"""Tests for the tray -> app microphone override sentinel."""

import logging

import pytest

from app.input_override import (
    ENV_PATH,
    InputDeviceOverride,
    default_override_path,
)


@pytest.fixture
def override_file(tmp_path):
    return tmp_path / "whisper.input_device"


def write(path, text: str) -> None:
    path.write_text(text, encoding="utf-8")


def test_missing_file_means_no_override(override_file):
    assert InputDeviceOverride(override_file).read() is None


def test_reads_the_selector_written_by_the_tray(override_file):
    write(override_file, "HP 320\r\n")
    assert InputDeviceOverride(override_file).read() == "HP 320"


def test_reads_through_a_utf8_bom(override_file):
    override_file.write_text("﻿Микрофон (HP 320)\r\n", encoding="utf-8")
    assert InputDeviceOverride(override_file).read() == "Микрофон (HP 320)"


def test_skips_leading_blank_lines(override_file):
    write(override_file, "\n   \nRealtek\nignored\n")
    assert InputDeviceOverride(override_file).read() == "Realtek"


def test_blank_file_means_no_override(override_file):
    write(override_file, "\n  \n")
    assert InputDeviceOverride(override_file).read() is None


def test_unreadable_path_is_logged_not_raised(tmp_path, caplog):
    log = logging.getLogger("test_input_override")
    override = InputDeviceOverride(tmp_path, log=log)
    with caplog.at_level(logging.WARNING, logger=log.name):
        assert override.read() is None
    assert "override read failed" in caplog.text


def test_first_poll_reports_the_current_state(override_file):
    write(override_file, "HP 320\n")
    change = InputDeviceOverride(override_file, min_interval_s=0).poll()
    assert change is not None and change.override == "HP 320"


def test_poll_stays_quiet_while_nothing_changes(override_file):
    write(override_file, "HP 320\n")
    override = InputDeviceOverride(override_file, min_interval_s=0)
    assert override.poll() is not None
    assert override.poll() is None


def test_poll_reports_a_new_selector(override_file):
    write(override_file, "HP 320\n")
    override = InputDeviceOverride(override_file, min_interval_s=0)
    override.poll()
    write(override_file, "Realtek USB Audio\n")
    change = override.poll()
    assert change is not None and change.override == "Realtek USB Audio"


def test_poll_reports_deletion_as_back_to_config(override_file):
    write(override_file, "HP 320\n")
    override = InputDeviceOverride(override_file, min_interval_s=0)
    override.poll()
    override_file.unlink()
    change = override.poll()
    assert change is not None and change.override is None


def test_poll_is_throttled_off_the_hotkey_loop(override_file):
    """The hotkey tick runs at ~100 Hz; the file must not be stat-ed that often."""
    write(override_file, "HP 320\n")
    override = InputDeviceOverride(override_file, min_interval_s=60)
    assert override.poll() is not None
    write(override_file, "Realtek USB Audio\n")
    assert override.poll() is None


def test_env_var_points_both_processes_at_the_same_file(tmp_path, monkeypatch):
    shared = tmp_path / "runtime" / "whisper.input_device"
    monkeypatch.setenv(ENV_PATH, str(shared))
    assert default_override_path() == shared
    assert InputDeviceOverride().path == shared
