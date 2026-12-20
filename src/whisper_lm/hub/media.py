"""Preview pictures for videos and waveforms for audio, made once and kept next to the recordings."""

from __future__ import annotations

from collections import deque
import json
import logging
from pathlib import Path
import threading
import wave

import numpy as np
from PySide6.QtCore import QObject, Qt, QTimer, QUrl, Signal
from PySide6.QtGui import QImage

_logger = logging.getLogger("whisper_lm")

PREVIEW_DIR = "previews"
WAVE_BARS = 160
_WAVE_VERSION = 1
_MAX_FRAMES_PER_BAR = 32_000  # two seconds at 16 kHz is plenty to judge how loud a stretch is
_POSTER_WIDTH = 960
_POSTER_TIMEOUT_MS = 12_000
_DARK = 14.0  # mean brightness (0-255) under which a frame says nothing about the video


def preview_paths(directory: Path, meeting_id: str) -> tuple[Path, Path]:
    """(picture, waveform) files for a meeting."""
    folder = directory / PREVIEW_DIR
    name = Path(meeting_id).name
    return folder / f"{name}.jpg", folder / f"{name}.wave"


def measure_wave(path: Path, bars: int = WAVE_BARS) -> list[float]:
    """Loudness of *bars* equal stretches of a 16-bit WAV, scaled so the loudest is 1.

    Long recordings are sampled rather than read whole: five hours of audio is 600 MB.
    """
    with wave.open(str(path), "rb") as source:
        if source.getsampwidth() != 2:
            return []
        channels, total = source.getnchannels(), source.getnframes()
        if total <= 0:
            return []
        levels: list[float] = []
        for bar in range(bars):
            start, stop = total * bar // bars, total * (bar + 1) // bars
            count = max(1, min(stop - start, _MAX_FRAMES_PER_BAR))
            source.setpos(min(start + max(0, (stop - start - count) // 2), total - 1))
            samples = np.frombuffer(source.readframes(count), dtype=np.int16).astype(np.float32)
            if channels > 1:
                samples = samples[: samples.size - samples.size % channels].reshape(-1, channels).mean(axis=1)
            levels.append(float(np.sqrt(np.mean(samples * samples))) if samples.size else 0.0)
    peak = max(levels)
    if peak < 8.0:  # silence; scaling it up would draw noise as speech
        return [0.0] * bars
    return [round(min(1.0, (level / peak) ** 0.6), 3) for level in levels]


class PreviewMaker(QObject):
    """Makes previews in the background, one at a time, and says when each is ready."""

    waveReady = Signal(str)
    posterReady = Signal(str)

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._waves: dict[str, list[float]] = {}
        self._wave_jobs: set[str] = set()
        self._queue: deque[tuple[str, Path, Path]] = deque()
        self._failed: set[str] = set()
        self._active: tuple[str, Path, Path] | None = None
        self._player: QObject | None = None
        self._sink: QObject | None = None
        self._spots: list[float] = []
        self._target_us = 0
        self._fallback: QImage | None = None
        self._timeout = QTimer(self)
        self._timeout.setSingleShot(True)
        self._timeout.setInterval(_POSTER_TIMEOUT_MS)
        self._timeout.timeout.connect(lambda: self._finish_poster(self._fallback))

    # --- waveforms ---

    def wave(self, meeting_id: str, audio: Path) -> list[float]:
        """The waveform if it is known, else [] now and `waveReady` later."""
        if meeting_id in self._waves:
            return self._waves[meeting_id]
        if meeting_id not in self._wave_jobs:
            self._wave_jobs.add(meeting_id)
            threading.Thread(target=self._load_wave, args=(meeting_id, audio), name="waveform", daemon=True).start()
        return []

    def _load_wave(self, meeting_id: str, audio: Path) -> None:
        cache = preview_paths(audio.parent, meeting_id)[1]
        levels: list[float] = []
        try:
            size = audio.stat().st_size
            try:
                saved = json.loads(cache.read_text(encoding="utf-8"))
                if saved["version"] == _WAVE_VERSION and saved["size"] == size:
                    levels = [float(level) for level in saved["bars"]]
            except (OSError, ValueError, KeyError, TypeError):
                pass
            if not levels:
                levels = measure_wave(audio)
                cache.parent.mkdir(parents=True, exist_ok=True)
                cache.write_text(json.dumps({"version": _WAVE_VERSION, "size": size, "bars": levels}), encoding="utf-8")
        except (OSError, EOFError, wave.Error) as exc:
            _logger.info("No waveform for %s: %s", meeting_id, exc)
        self._waves[meeting_id] = levels
        try:
            self.waveReady.emit(meeting_id)
        except RuntimeError:  # the app closed while this was running
            pass

    # --- pictures ---

    def poster(self, meeting_id: str, video: Path) -> str:
        """File URL of the picture if there is one, else '' now and `posterReady` later."""
        picture = preview_paths(video.parent, meeting_id)[0]
        if picture.is_file():
            return QUrl.fromLocalFile(str(picture)).toString()
        waiting = {job[0] for job in self._queue} | ({self._active[0]} if self._active else set())
        if meeting_id not in waiting and meeting_id not in self._failed:
            self._queue.append((meeting_id, video, picture))
            QTimer.singleShot(0, self._next_poster)
        return ""

    def _next_poster(self) -> None:
        if self._active is not None or not self._queue:
            return
        from PySide6.QtMultimedia import QMediaPlayer, QVideoSink

        self._active = self._queue.popleft()
        self._waiting_for_load = True
        self._spots = [0.12, 0.35, 0.6]
        self._fallback = None
        if self._player is None:
            self._player = QMediaPlayer(self)  # without an audio output it stays silent
            self._sink = QVideoSink(self)
            self._player.setVideoSink(self._sink)
            self._player.mediaStatusChanged.connect(self._on_status)
            self._player.errorOccurred.connect(lambda *_args: self._finish_poster(None))
            self._sink.videoFrameChanged.connect(self._on_frame, Qt.ConnectionType.QueuedConnection)
        self._timeout.start()
        self._player.setSource(QUrl.fromLocalFile(str(self._active[1])))

    def _on_status(self, status: object) -> None:
        from PySide6.QtMultimedia import QMediaPlayer

        if self._active is None:
            return
        if status == QMediaPlayer.MediaStatus.LoadedMedia and self._waiting_for_load:
            # Pausing and seeking can emit LoadedMedia again.
            self._waiting_for_load = False
            self._seek_next_spot()
        elif status == QMediaPlayer.MediaStatus.InvalidMedia:
            self._finish_poster(None)

    def _seek_next_spot(self) -> None:
        spot = self._spots.pop(0)
        target = int(self._player.duration() * spot)
        self._target_us = target * 1000
        self._player.pause()
        self._player.setPosition(target)

    def _on_frame(self, frame: object) -> None:
        if self._active is None or not frame.isValid():
            return
        image = frame.toImage()
        if image.isNull():
            return
        small = image.scaledToWidth(min(_POSTER_WIDTH, image.width()), Qt.TransformationMode.SmoothTransformation)
        self._fallback = small
        if 0 <= frame.startTime() < self._target_us // 2:
            return  # the opening frame, shown before the jump lands
        if self._spots and _brightness(small) < _DARK:
            self._seek_next_spot()
            return
        self._finish_poster(small)

    def _finish_poster(self, image: QImage | None) -> None:
        if self._active is None:
            return
        (meeting_id, _video, picture), self._active = self._active, None
        self._timeout.stop()
        self._player.stop()
        self._player.setSource(QUrl())  # let go of the file so the meeting can be deleted
        saved = False
        if image is not None:
            try:
                picture.parent.mkdir(parents=True, exist_ok=True)
                saved = image.convertToFormat(QImage.Format.Format_RGB888).save(str(picture), "JPG", 84)
            except OSError as exc:
                _logger.info("Could not save a preview picture: %s", exc)
        if saved:
            self.posterReady.emit(meeting_id)
        else:
            self._failed.add(meeting_id)
        QTimer.singleShot(0, self._next_poster)

    def forget(self, meeting_id: str) -> None:
        """Stop working on a meeting that is about to be deleted."""
        self._queue = deque(job for job in self._queue if job[0] != meeting_id)
        self._waves.pop(meeting_id, None)
        self._wave_jobs.discard(meeting_id)
        if self._active is not None and self._active[0] == meeting_id:
            self._finish_poster(None)

    def close(self) -> None:
        self._queue.clear()
        if self._active is not None:
            self._finish_poster(None)


def _brightness(image: QImage) -> float:
    tiny = image.scaled(16, 9).convertToFormat(QImage.Format.Format_Grayscale8)
    return sum(tiny.pixelColor(x, y).red() for x in range(16) for y in range(9)) / 144.0

