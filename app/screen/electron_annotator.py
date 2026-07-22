"""Electron + React screenshot annotator bridge.

The Python screen pipeline still owns hotkeys, capture, and final save
folders. This bridge hands the cropped screenshot to the Electron UI and
waits for `output.png` plus optional `annotations.json`.
"""

from __future__ import annotations

import json
import queue as _queue
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image


def _tk_annotate_image(root, image_np, event_queue, commit_event):
    """Lazy import of the Tk fallback annotator.

    Tkinter is optional on Linux; deferring the import until the
    Electron path actually fails keeps the screen subsystem usable on
    headless / Tk-less setups, at the cost of an error here when both
    paths are unavailable.
    """
    from .annotator import annotate_image as _impl
    return _impl(root, image_np, event_queue, commit_event)


REPO_ROOT = Path(__file__).resolve().parents[2]
ELECTRON_MAIN = REPO_ROOT / "electron" / "annotator" / "main.js"
ELECTRON_DIST = REPO_ROOT / "dist" / "index.html"


def _electron_executable() -> Path | None:
    bin_name = "electron.cmd" if sys.platform == "win32" else "electron"
    local = REPO_ROOT / "node_modules" / ".bin" / bin_name
    if local.exists():
        return local
    found = shutil.which("electron")
    return Path(found) if found else None


def _electron_available() -> bool:
    return (
        ELECTRON_MAIN.exists()
        and ELECTRON_DIST.exists()
        and _electron_executable() is not None
    )


def start_annotation_session(image_np):
    """Start the Electron annotator and return session details.

    The caller owns waiting for the process and cleaning up the temporary
    directory. Returns None when Electron is unavailable.
    """
    if not _electron_available():
        return None

    electron = _electron_executable()
    h, w = image_np.shape[:2]
    session_dir = Path(tempfile.mkdtemp(prefix="whisper_annotator_"))
    input_path = session_dir / "input.png"
    request_path = session_dir / "request.json"

    try:
        Image.fromarray(image_np).save(input_path)
        request_path.write_text(
            json.dumps(
                {
                    "imagePath": str(input_path),
                    "size": {"width": w, "height": h},
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )

        proc = subprocess.Popen(
            [str(electron), str(ELECTRON_MAIN), str(session_dir)],
            cwd=str(REPO_ROOT),
        )
    except Exception:
        shutil.rmtree(session_dir, ignore_errors=True)
        raise
    return {
        "proc": proc,
        "session_dir": session_dir,
        "result_path": session_dir / "result.json",
        "output_path": session_dir / "output.png",
        "metadata_path": session_dir / "annotations.json",
    }


def _collect_outputs(session_dir, result):
    """Read PNG bytes for every file listed in result.outputs."""
    outputs = result.get("outputs") or []
    if not outputs:
        # Backwards-compatible single-file fallback.
        legacy = session_dir / "output.png"
        if legacy.exists():
            outputs = [{"file": "output.png", "noteId": None, "noteName": None}]
    images = []
    for entry in outputs:
        file_name = entry.get("file") if isinstance(entry, dict) else entry
        if not file_name:
            continue
        path = session_dir / file_name
        if not path.exists():
            continue
        images.append(
            {
                "image": np.array(Image.open(path).convert("RGB")),
                "note_id": entry.get("noteId") if isinstance(entry, dict) else None,
                "note_name": entry.get("noteName") if isinstance(entry, dict) else None,
            }
        )
    return images


def wait_annotation_session(session):
    """Wait for an Electron annotation session and return its result."""
    proc = session["proc"]
    session_dir = session["session_dir"]
    result_path = session["result_path"]
    metadata_path = session["metadata_path"]

    try:
        proc.wait()
        if not result_path.exists():
            return None

        result = json.loads(result_path.read_text(encoding="utf-8"))
        if not result.get("ok"):
            return None

        images = _collect_outputs(session_dir, result)
        if not images:
            return None

        png_only = bool(result.get("pngOnly"))
        if not png_only and not metadata_path.exists():
            return None

        metadata = (
            None
            if png_only
            else json.loads(metadata_path.read_text(encoding="utf-8"))
        )
        return {
            "image": images[0]["image"],
            "images": images,
            "metadata": metadata,
            "clipboard_image": bool(result.get("copyImageToClipboard")),
            "png_only": png_only,
        }
    finally:
        shutil.rmtree(session_dir, ignore_errors=True)


def annotate_image(root, image_np, event_queue=None, commit_event="shot_edit"):
    """Run Electron or the Tk fallback until this annotation is committed.

    Electron commits from its own Save controls. ``event_queue`` remains
    optional for the legacy hotkey-commit path and the Tk fallback.
    """
    if not _electron_available():
        return _tk_annotate_image(root, image_np, event_queue, commit_event)

    electron = _electron_executable()
    h, w = image_np.shape[:2]

    with tempfile.TemporaryDirectory(prefix="whisper_annotator_") as tmp:
        session_dir = Path(tmp)
        input_path = session_dir / "input.png"
        request_path = session_dir / "request.json"
        result_path = session_dir / "result.json"
        metadata_path = session_dir / "annotations.json"

        Image.fromarray(image_np).save(input_path)
        request_path.write_text(
            json.dumps(
                {
                    "imagePath": str(input_path),
                    "size": {"width": w, "height": h},
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )

        proc = subprocess.Popen(
            [str(electron), str(ELECTRON_MAIN), str(session_dir)],
            cwd=str(REPO_ROOT),
        )

        try:
            while proc.poll() is None:
                if event_queue is not None:
                    try:
                        ev = event_queue.get_nowait()
                    except _queue.Empty:
                        ev = None
                    if ev == commit_event:
                        (session_dir / "commit").write_text("1", encoding="utf-8")
                    elif ev is not None:
                        # Drop non-commit hotkeys while the annotator owns focus.
                        pass
                if root is not None:
                    try:
                        root.update()
                    except Exception:
                        pass
                time.sleep(0.05)
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=2.0)

        if not result_path.exists():
            return _tk_annotate_image(root, image_np, event_queue, commit_event)

        result = json.loads(result_path.read_text(encoding="utf-8"))
        if not result.get("ok"):
            return None
        images = _collect_outputs(session_dir, result)
        if not images:
            return _tk_annotate_image(root, image_np, event_queue, commit_event)

        png_only = bool(result.get("pngOnly"))
        if not png_only and not metadata_path.exists():
            return _tk_annotate_image(root, image_np, event_queue, commit_event)

        metadata = (
            None
            if png_only
            else json.loads(metadata_path.read_text(encoding="utf-8"))
        )
        return {
            "image": images[0]["image"],
            "images": images,
            "metadata": metadata,
            "clipboard_image": bool(result.get("copyImageToClipboard")),
            "png_only": png_only,
        }
