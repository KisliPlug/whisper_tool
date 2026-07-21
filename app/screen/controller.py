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
import threading
from datetime import datetime
from pathlib import Path
from typing import Any

from PIL import Image

from app import platform
from . import sounds
from .exporter import export_all
from .electron_annotator import annotate_image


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
        # Edit-screenshot annotators run on their own daemon threads so
        # several can be open at once; kept only for liveness/logging.
        self._annotators: list[threading.Thread] = []

    # ── Public API ────────────────────────────────────────────────────
    def start(self):
        self._running = True
        self._worker = threading.Thread(target=self._run, daemon=True)
        self._worker.start()

    def stop(self):
        self._running = False
        self._events.put("__shutdown__")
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
                "SHOT_ANNOTATE| region=%dx%d, opening annotator "
                "(save: Save button / Ctrl+S · clipboard: Ctrl+Shift+S · Cancel to abort)",
                cropped.shape[1], cropped.shape[0],
            )
            # Run the annotator + its final save on a background thread so
            # the worker returns to idle right away. Multiple annotators can
            # then be open at once; each commits itself from its own UI.
            t = threading.Thread(
                target=self._annotate_and_persist,
                args=(cropped, region),
                daemon=True,
            )
            self._annotators = [a for a in self._annotators if a.is_alive()]
            self._annotators.append(t)
            t.start()
            return

        self._persist_screenshot(
            save_array=cropped,
            annotation_metadata=None,
            copied_image_to_clipboard=False,
            edit=False,
            region=region,
        )

    def _annotate_and_persist(self, cropped, region):
        """Run one annotator window to completion, then save its result.

        Executed on a dedicated daemon thread (one per open annotator) so
        several annotators can be open simultaneously. The annotator
        commits itself from its own UI, so we no longer hand it the hotkey
        queue — a second SUPER+C simply spawns another of these.
        """
        try:
            annotation_result = annotate_image(None, cropped, None)
        except Exception:
            self.log.exception("SHOT_ERROR   | annotator failed")
            self._notify(
                title="Screenshot Failed",
                message="The annotator could not be opened.",
                ok=False,
                subject_label="Action",
                subject="edit",
            )
            return
        if annotation_result is None:
            self.log.info("SHOT_CANCEL  | annotation aborted")
            return
        self._persist_screenshot(
            save_array=annotation_result["image"],
            annotation_metadata=annotation_result["metadata"],
            copied_image_to_clipboard=bool(annotation_result.get("clipboard_image")),
            edit=True,
            region=region,
        )

    def _persist_screenshot(self, save_array, annotation_metadata,
                            copied_image_to_clipboard, edit, region):
        """Write the PNG (+ annotations JSON), copy to clipboard, notify.

        Runs inline for plain shots and on the annotator thread for edited
        ones — so the output directory is created with an exclusive mkdir
        and a numeric suffix on collision, keeping two annotators that save
        within the same second from clobbering each other.
        """
        mode = "edit" if edit else "plain"
        out_prefix = "screenshot_edited_" if edit else "screenshot_"
        base_name = out_prefix + datetime.now().strftime("%Y%m%d_%H%M%S")
        n = 1
        while True:
            name = base_name if n == 1 else f"{base_name}-{n}"
            out_dir = self.output_dir / name
            try:
                out_dir.mkdir(parents=True, exist_ok=False)
                break
            except FileExistsError:
                n += 1
        png_path = out_dir / "screenshot.png"
        metadata_path = out_dir / "annotations.json"
        try:
            Image.fromarray(save_array).save(png_path)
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
                subject=str(png_path),
            )
            return
        clip_note = ""
        clip_error = None
        clipboard_path = out_dir if edit else png_path
        if copied_image_to_clipboard:
            # The annotator's own clipboard.writeImage doesn't persist past its
            # exit on Wayland/X11, so re-publish the saved PNG from a resident
            # clipboard holder (wl-copy/xclip). No-op on Windows.
            try:
                platform.clipboard_copy_image(str(png_path))
                clip_note = " (image copied to clipboard)"
            except Exception as e:
                clip_error = str(e)
                clip_note = f" (clipboard failed: {e})"
        else:
            try:
                platform.clipboard_copy(str(clipboard_path))
            except Exception as e:
                clip_error = str(e)
                clip_note = f" (clipboard failed: {e})"
        self.log.info(
            "SHOT_SAVED   | mode=%s region=%dx%d file=%s clipboard=%s%s",
            mode, region[2], region[3], png_path, clipboard_path, clip_note,
        )
        shot_name = "Annotated Screenshot" if edit else "Screenshot"
        subject_label = "Folder" if edit else "File"
        subject_path = out_dir if edit else png_path
        if clip_error is not None:
            self._notify(
                title=f"{shot_name} Saved, Clipboard Failed",
                message=f"Image saved, but clipboard copy failed: {clip_error}",
                ok=False,
                subject_label=subject_label,
                subject=str(subject_path),
            )
        else:
            if copied_image_to_clipboard:
                detail = "Image and annotations JSON saved. Edited image copied to clipboard."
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

    def _drain_events(self):
        while True:
            try:
                self._events.get_nowait()
            except queue.Empty:
                break
