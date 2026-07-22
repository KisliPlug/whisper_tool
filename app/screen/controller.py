"""Screen capture controller — serial state machine for video + screenshot.

Owns a single, long-lived Tk root that lives for the entire lifetime of
the worker thread. `select_region` and `BorderIndicator` place Toplevel
widgets on this root — NEVER their own Tk() — so all Tk operations
stay on one thread. Cross-thread Tk usage triggers
"Tcl_AsyncDelete: async handler deleted by the wrong thread" panics.

External callers (hotkey handlers) enqueue events via
`post_video_toggle()` / `post_screenshot()`; the worker thread drains
the queue, pumping Tk's event loop between events so border windows
stay responsive.
"""

import json
import queue
import re
import subprocess
import threading
from datetime import datetime
from pathlib import Path
from typing import Any

from PIL import Image

from app import platform
from . import sounds
from .exporter import export_all
from .electron_annotator import (
    annotate_image,
    start_annotation_session,
    wait_annotation_session,
)


_SLUG_RE = re.compile(r"[^\w\-]+", re.UNICODE)


def _slugify(name) -> str:
    if not name:
        return ""
    cleaned = _SLUG_RE.sub("_", str(name).strip()).strip("_")
    return cleaned[:40]


def _set_clipboard_files(paths: list[Path]) -> tuple[bool, str | None]:
    """Place file references on the Windows clipboard via PowerShell."""
    add_lines = []
    for path in paths:
        escaped = str(path).replace("'", "''")
        add_lines.append(f"$null = $paths.Add('{escaped}')")
    script = "; ".join(
        [
            "Add-Type -AssemblyName System.Windows.Forms",
            "$paths = New-Object System.Collections.Specialized.StringCollection",
            *add_lines,
            "[System.Windows.Forms.Clipboard]::SetFileDropList($paths)",
        ]
    )
    try:
        proc = subprocess.run(
            [
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-Sta",
                "-Command",
                script,
            ],
            capture_output=True,
            text=True,
            timeout=10,
        )
    except Exception as e:
        return False, str(e)
    if proc.returncode != 0:
        return False, (proc.stderr or "powershell exited non-zero").strip()
    return True, None



class ScreenController:
    def __init__(self, config, log, notifier=None):
        self.config = config
        self.log = log
        self.notifier = notifier
        self.output_dir = Path(config.output_dir).expanduser()
        self.output_dir.mkdir(parents=True, exist_ok=True)
        self._events: queue.Queue = queue.Queue()
        self._worker = None
        self._running = False
        # Tk root is optional on Linux when tkinter isn't installed; the
        # platform helpers tolerate ``None`` and fall back to slurp/grim.
        self._root: Any | None = None
        self._state = "idle"  # or "recording_video"
        self._recorder = None
        self._border: Any | None = None
        self._rec_region = None
        self._save_lock = threading.Lock()
        self._annotators_lock = threading.Lock()
        self._annotator_processes = set()

    # ── Public API ────────────────────────────────────────────────────
    def start(self):
        self._running = True
        self._worker = threading.Thread(target=self._run, daemon=True)
        self._worker.start()

    def stop(self):
        self._running = False
        self._events.put("__shutdown__")
        self._terminate_active_annotators()
        if self._worker is not None:
            self._worker.join(timeout=5.0)

    def post_video_toggle(self):
        self.log.info("KEY          | video hotkey pressed")
        self._events.put("video")

    def post_screenshot(self):
        self.log.info("KEY          | screenshot hotkey pressed (plain)")
        self._events.put("shot_plain")

    def post_screenshot_edit(self):
        # Each press starts a *new* annotator window (they run concurrently
        # and each saves itself from its own UI). No longer a commit toggle.
        self.log.info("KEY          | screenshot-edit hotkey pressed")
        self._events.put("shot_edit")

    # ── Worker loop ───────────────────────────────────────────────────
    def _run(self):
        self._root = platform.make_tk_root()
        try:
            while self._running:
                try:
                    ev = self._events.get(timeout=0.1)
                except queue.Empty:
                    self._pump()
                    continue
                if ev == "__shutdown__":
                    if self._state == "recording_video":
                        try:
                            self._finish_video()
                        except Exception:
                            self.log.exception(
                                "VIDEO_ERROR  | shutdown cleanup failed"
                            )
                    break
                try:
                    if ev == "video":
                        self._handle_video()
                    elif ev == "shot_plain":
                        self._handle_screenshot(edit=False)
                    elif ev == "shot_edit":
                        self._handle_screenshot(edit=True)
                except Exception:
                    tag = "VIDEO_ERROR  " if ev == "video" else "SHOT_ERROR   "
                    self.log.exception("%s| handler for ev=%s failed", tag, ev)
                    if ev == "video":
                        self._state = "idle"
                self._pump()
        except Exception:
            # Worker loop itself died — without this the thread would
            # just disappear and the screen hotkeys would silently stop
            # working with no clue in the log.
            self.log.exception("SCREEN_FATAL | worker loop crashed")
            raise
        finally:
            if self._border is not None:
                try:
                    self._border.hide()
                except Exception:
                    pass
                self._border = None
            try:
                if self._root is not None:
                    self._root.destroy()
            except Exception:
                pass
            self._root = None

    def _pump(self):
        """Process any pending Tk events (WM_PAINT, etc.) without blocking."""
        if self._root is None:
            return
        try:
            self._root.update()
        except Exception:
            pass

    def _notify(
        self,
        title: str,
        message: str,
        ok: bool,
        subject_label: str | None = None,
        subject: str | None = None,
        detail: str | None = None,
    ) -> None:
        if self.notifier is None:
            return
        self.notifier.show_event(
            title=title,
            message=message,
            ok=ok,
            subject_label=subject_label,
            subject=subject,
            detail=detail,
        )

    # ── Video ─────────────────────────────────────────────────────────
    def _handle_video(self):
        if self._state == "idle":
            region = platform.select_region(self._root)
            if region is None:
                self.log.info("VIDEO_CANCEL | selection aborted")
                return
            self._rec_region = region
            self._recorder = platform.make_video_recorder(region, fps=self.config.video_fps)
            self._recorder.start()
            self._border = platform.make_border_indicator(self._root, region)
            self._border.show()
            sounds.video_start()
            self._state = "recording_video"
            self.log.info(
                "VIDEO_START  | region=%dx%d at (%d,%d)",
                region[2], region[3], region[0], region[1],
            )
        elif self._state == "recording_video":
            self._finish_video()

    def _finish_video(self):
        sounds.video_stop()
        if self._border is not None:
            self._border.hide()
            self._border = None
        frames, fps = self._recorder.stop()
        self._recorder = None
        self._state = "idle"
        if not frames:
            self.log.warning("VIDEO_EMPTY  | no frames captured")
            self._notify(
                title="Recording Failed",
                message="No frames were captured for this recording.",
                ok=False,
                subject_label="Action",
                subject="screen-record",
            )
            self._rec_region = None
            return
        duration = len(frames) / fps
        out_dir = self.output_dir / datetime.now().strftime("%Y%m%d_%H%M%S")
        out_dir.mkdir(parents=True, exist_ok=True)
        export_error = None
        try:
            export_all(frames, fps, out_dir)
        except Exception as e:
            export_error = str(e)
            self.log.error("VIDEO_ERROR  | export failed: %s", e)
        clip_error = None
        clip_note = ""
        try:
            platform.clipboard_copy(str(out_dir))
        except Exception as e:
            clip_error = str(e)
            clip_note = f" (clipboard failed: {e})"
        self.log.info(
            "VIDEO_END    | frames=%d duration=%.2fs region=%dx%d path=%s%s",
            len(frames), duration,
            self._rec_region[2], self._rec_region[3], out_dir, clip_note,
        )
        if export_error is not None:
            self._notify(
                title="Recording Failed",
                message=f"Failed to export recording: {export_error}",
                ok=False,
                subject_label="Folder",
                subject=str(out_dir),
                detail=(
                    "Folder path copied to clipboard."
                    if clip_error is None
                    else f"Clipboard copy also failed: {clip_error}"
                ),
            )
        elif clip_error is not None:
            self._notify(
                title="Recording Saved, Clipboard Failed",
                message=f"GIF, MP4 and frame grid saved, but folder path was not copied: {clip_error}",
                ok=False,
                subject_label="Folder",
                subject=str(out_dir),
            )
        else:
            self._notify(
                title="Recording Saved",
                message="GIF, MP4 and frame grid saved. Folder path copied to clipboard.",
                ok=True,
                subject_label="Folder",
                subject=str(out_dir),
            )
        self._rec_region = None

    # ── Screenshot ────────────────────────────────────────────────────
    def _handle_screenshot(self, edit: bool):
        """Plain (edit=False) or annotated (edit=True) screenshot flow.

        Both start with the same region selection. Plain saves the cropped
        PNG immediately. Edit hands the crop to an annotator that runs on
        its own background thread and commits itself from its own UI (Save
        button / Ctrl+S, Ctrl+Shift+S for clipboard). Because the worker
        returns to idle as soon as the region is captured, a second
        SUPER+C opens another annotator alongside the first.
        """
        if self._state != "idle":
            self.log.info("SHOT_IGNORED | video recording in progress")
            self._notify(
                title="Screenshot Failed",
                message="Stop the active video recording before taking a screenshot.",
                ok=False,
                subject_label="Action",
                subject="screenshot",
            )
            return
        mode = "edit" if edit else "plain"
        self.log.info(
            "SHOT_START   | mode=%s, capturing frozen snapshot for region select",
            mode,
        )
        native_grab = getattr(platform, "grab_region", None)
        if self._root is None and native_grab is not None:
            # Wayland-native path: no usable Tk overlay, so let slurp pick the
            # region and grim capture exactly those pixels. Avoids the mss
            # frozen snapshot, which on Wayland returns black and whose pixel
            # space doesn't match slurp's logical multi-monitor coordinates
            # (the "empty region after crop" failure on HiDPI/secondary mons).
            try:
                cropped = native_grab()
            except Exception as e:
                self.log.error("SHOT_ERROR   | capture failed: %s", e)
                self._notify(
                    title="Screenshot Failed",
                    message=f"Could not capture the screen: {e}",
                    ok=False,
                    subject_label="Action",
                    subject=mode,
                )
                return
            if cropped is None:
                self.log.info("SHOT_CANCEL  | selection aborted (mode=%s)", mode)
                return
            # grab_region() returns only the pixels; synthesize a region tuple
            # (x, y, w, h) from the crop so the shared SHOT_SAVED log and any
            # region-based reporting below work on the Wayland-native path too.
            region = (0, 0, cropped.shape[1], cropped.shape[0])
        else:
            try:
                frozen, mon = platform.capture_primary_screen()
            except Exception as e:
                self.log.error("SHOT_ERROR   | capture failed: %s", e)
                self._notify(
                    title="Screenshot Failed",
                    message=f"Could not capture the screen: {e}",
                    ok=False,
                    subject_label="Action",
                    subject=mode,
                )
                return
            region = platform.select_region(self._root, frozen_image=frozen, monitor=mon)
            if region is None:
                self.log.info("SHOT_CANCEL  | selection aborted (mode=%s)", mode)
                return
            x, y, w, h = region
            lx = max(0, x - mon["left"])
            ly = max(0, y - mon["top"])
            rx = min(frozen.shape[1], lx + w)
            ry = min(frozen.shape[0], ly + h)
            cropped = frozen[ly:ry, lx:rx]

        if cropped is None or cropped.size == 0:
            self.log.error("SHOT_ERROR   | empty region after crop")
            self._notify(
                title="Screenshot Failed",
                message="The selected region was empty after cropping.",
                ok=False,
                subject_label="Action",
                subject=mode,
            )
            return

        if edit:
            self.log.info(
                "SHOT_ANNOTATE| region=%dx%d, launching annotator",
                region[2], region[3],
            )
            try:
                session = start_annotation_session(cropped)
            except Exception as e:
                self.log.exception("SHOT_ERROR   | failed to launch annotator: %s", e)
                self._notify(
                    title="Screenshot Failed",
                    message=f"Could not launch the annotator: {e}",
                    ok=False,
                    subject_label="Action",
                    subject="annotated-screenshot",
                )
                return
            if session is not None:
                self._track_annotator(session["proc"])
                threading.Thread(
                    target=self._finish_annotation_session,
                    args=(session, region),
                    name="screen-annotator-save",
                    daemon=True,
                ).start()
                return

            self._state = "annotating_shot"
            annotation_result = annotate_image(
                self._root, cropped, self._events,
                commit_event="shot_edit",
            )
            self._state = "idle"
            # Drop any hotkey events that piled up while the annotator
            # was blocking the worker — otherwise a stray F17/F20 tap
            # during annotation would fire the moment the window closes.
            self._drain_events()
            if annotation_result is None:
                self.log.info("SHOT_CANCEL  | annotation aborted")
                return
            self._save_screenshot_result(
                save_array=annotation_result["image"],
                extra_images=annotation_result.get("images"),
                annotation_metadata=annotation_result.get("metadata"),
                copy_files_to_clipboard=bool(annotation_result.get("clipboard_image")),
                png_only=bool(annotation_result.get("png_only")),
                edit=True,
                region=region,
            )
            return

        self._save_screenshot_result(
            save_array=cropped,
            extra_images=None,
            annotation_metadata=None,
            copy_files_to_clipboard=False,
            png_only=False,
            edit=False,
            region=region,
        )

    def _finish_annotation_session(self, session, region):
        try:
            annotation_result = wait_annotation_session(session)
        except Exception as e:
            self.log.exception("SHOT_ERROR   | annotator session failed: %s", e)
            self._notify(
                title="Screenshot Failed",
                message=f"Annotator failed before saving: {e}",
                ok=False,
                subject_label="Action",
                subject="annotated-screenshot",
            )
            return
        finally:
            self._untrack_annotator(session["proc"])

        if annotation_result is None:
            self.log.info("SHOT_CANCEL  | annotation aborted")
            return

        self._save_screenshot_result(
            save_array=annotation_result["image"],
            extra_images=annotation_result.get("images"),
            annotation_metadata=annotation_result.get("metadata"),
            copy_files_to_clipboard=bool(annotation_result.get("clipboard_image")),
            png_only=bool(annotation_result.get("png_only")),
            edit=True,
            region=region,
        )

    def _save_screenshot_result(
        self,
        save_array,
        extra_images,
        annotation_metadata,
        copy_files_to_clipboard: bool,
        png_only: bool,
        edit: bool,
        region,
    ):
        mode = "edit" if edit else "plain"
        with self._save_lock:
            saved_paths: list[Path] = []
            try:
                if png_only:
                    self.output_dir.mkdir(parents=True, exist_ok=True)
                    out_dir = None
                    metadata_path = None
                    images = extra_images or [{"image": save_array, "note_name": None}]
                    stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
                    used_stems: set[str] = set()
                    single = len(images) == 1
                    for index, entry in enumerate(images):
                        if single:
                            stem = "screenshot"
                        else:
                            slug = _slugify(entry.get("note_name")) or f"note_{index + 1}"
                            stem = f"screenshot_{slug}"
                            base_stem = stem
                            suffix = 2
                            while stem in used_stems:
                                stem = f"{base_stem}_{suffix}"
                                suffix += 1
                            used_stems.add(stem)
                        png_path = self._unique_png_path(stem, stamp=stamp)
                        Image.fromarray(entry["image"]).save(png_path)
                        saved_paths.append(png_path)
                else:
                    out_prefix = "screenshot_edited_" if edit else "screenshot_"
                    out_dir = self._unique_output_dir(out_prefix)
                    out_dir.mkdir(parents=True, exist_ok=False)
                    primary = out_dir / "screenshot.png"
                    Image.fromarray(save_array).save(primary)
                    saved_paths.append(primary)
                    metadata_path = out_dir / "annotations.json"
                    if annotation_metadata is not None:
                        with metadata_path.open("w", encoding="utf-8") as f:
                            json.dump(annotation_metadata, f, ensure_ascii=False, indent=2)
                sounds.shutter()
            except Exception as e:
                self.log.error("SHOT_ERROR   | save failed: %s", e)
                self._notify(
                    title="Screenshot Failed",
                    message=f"Could not save the screenshot: {e}",
                    ok=False,
                    subject_label="File",
                    subject=str(saved_paths[0] if saved_paths else self.output_dir),
                )
                return

            primary_path = saved_paths[0]
            clip_note = ""
            clip_error = None
            if copy_files_to_clipboard and saved_paths:
                if platform.PLATFORM_NAME == "windows":
                    ok, err = _set_clipboard_files(saved_paths)
                    if ok:
                        if len(saved_paths) == 1:
                            clip_note = " (image file copied to clipboard)"
                        else:
                            clip_note = f" ({len(saved_paths)} image files copied to clipboard)"
                    else:
                        clip_error = err
                        clip_note = f" (clipboard failed: {err})"
                else:
                    try:
                        platform.clipboard_copy_image(str(primary_path))
                        if len(saved_paths) == 1:
                            clip_note = " (image copied to clipboard)"
                        else:
                            clip_note = " (first image copied to clipboard)"
                    except Exception as e:
                        clip_error = str(e)
                        clip_note = f" (clipboard failed: {e})"
            else:
                target = out_dir if (edit and not png_only and out_dir is not None) else primary_path
                try:
                    platform.clipboard_copy(str(target))
                except Exception as e:
                    clip_error = str(e)
                    clip_note = f" (clipboard failed: {e})"

        self.log.info(
            "SHOT_SAVED   | mode=%s region=%dx%d files=%d primary=%s%s",
            mode, region[2], region[3], len(saved_paths), primary_path, clip_note,
        )
        shot_name = "Annotated Screenshot" if edit and not png_only else "Screenshot"
        if edit and not png_only and out_dir is not None:
            subject_label = "Folder"
            subject_path = out_dir
        else:
            subject_label = "Files" if len(saved_paths) > 1 else "File"
            subject_path = (
                ", ".join(str(p) for p in saved_paths)
                if len(saved_paths) > 1
                else primary_path
            )
        if clip_error is not None:
            self._notify(
                title=f"{shot_name} Saved, Clipboard Failed",
                message=f"Image saved, but clipboard copy failed: {clip_error}",
                ok=False,
                subject_label=subject_label,
                subject=str(subject_path),
            )
        else:
            if copy_files_to_clipboard:
                if platform.PLATFORM_NAME == "windows":
                    detail = (
                        f"{len(saved_paths)} flattened PNG(s) saved and copied to clipboard."
                        if len(saved_paths) > 1
                        else "Flattened PNG saved and copied to clipboard."
                    )
                elif len(saved_paths) > 1:
                    detail = (
                        f"{len(saved_paths)} flattened PNG(s) saved. "
                        "First image copied to clipboard."
                    )
                else:
                    detail = "Flattened PNG saved and copied to clipboard."
            elif png_only:
                detail = (
                    f"{len(saved_paths)} flattened PNG(s) saved. First file path copied to clipboard."
                    if len(saved_paths) > 1
                    else "Flattened PNG saved. File path copied to clipboard."
                )
            else:
                detail = (
                    "Image and annotations JSON saved. Folder path copied to clipboard."
                    if edit
                    else "Image saved. File path copied to clipboard."
                )
            self._notify(
                title=f"{shot_name} Saved",
                message=detail,
                ok=True,
                subject_label=subject_label,
                subject=str(subject_path),
            )

    def _unique_output_dir(self, prefix: str) -> Path:
        stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
        base = self.output_dir / f"{prefix}{stamp}"
        if not base.exists():
            return base
        for index in range(2, 1000):
            candidate = self.output_dir / f"{prefix}{stamp}_{index}"
            if not candidate.exists():
                return candidate
        return self.output_dir / f"{prefix}{datetime.now().strftime('%Y%m%d_%H%M%S_%f')}"

    def _unique_png_path(self, stem: str, stamp: str | None = None) -> Path:
        if stamp is None:
            stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
        base = self.output_dir / f"{stem}_{stamp}.png"
        if not base.exists():
            return base
        for index in range(2, 1000):
            candidate = self.output_dir / f"{stem}_{stamp}_{index}.png"
            if not candidate.exists():
                return candidate
        return self.output_dir / f"{stem}_{datetime.now().strftime('%Y%m%d_%H%M%S_%f')}.png"

    def _track_annotator(self, proc) -> None:
        with self._annotators_lock:
            self._annotator_processes.add(proc)

    def _untrack_annotator(self, proc) -> None:
        with self._annotators_lock:
            self._annotator_processes.discard(proc)

    def _terminate_active_annotators(self) -> None:
        with self._annotators_lock:
            processes = list(self._annotator_processes)
        for proc in processes:
            if proc.poll() is None:
                try:
                    proc.terminate()
                    proc.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    try:
                        proc.kill()
                        proc.wait(timeout=2.0)
                    except Exception:
                        pass
                except Exception:
                    pass
        with self._annotators_lock:
            self._annotator_processes.clear()

    def _drain_events(self):
        while True:
            try:
                self._events.get_nowait()
            except queue.Empty:
                break
