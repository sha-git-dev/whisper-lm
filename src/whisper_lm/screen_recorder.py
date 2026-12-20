"""Records a monitor or a single app window to MP4, with the meeting recorder's mixed audio.

Video capture and encoding use Qt Multimedia (hardware H.264 where available). Audio arrives from the
meeting worker thread and is placed on the video timeline by wall clock, because the mixer returns
nothing at all for fully silent stretches and counting samples alone would drift.
"""

from __future__ import annotations

import logging
import threading
import time
from collections import deque
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

import numpy as np
from PySide6.QtCore import QEventLoop, QObject, QTimer, QUrl, Signal
from PySide6.QtGui import QGuiApplication

logger = logging.getLogger(__name__)

VIDEO_QUALITIES = {"small": "Smaller files", "balanced": "Balanced", "sharp": "Sharpest"}
# Captured frames reach the encoder slightly after the sound they belong to (measured end to end).
VIDEO_LATENCY_S = 0.13
_JITTER_S = 0.12
_BUFFER_SAMPLES = 1600


@dataclass(slots=True)
class CaptureTarget:
    """A monitor or window the user can record. `handle` is the QScreen or QCapturableWindow."""

    kind: str  # "screen" | "window"
    label: str
    handle: Any


class AudioTimeline:
    """Turns wall-clock-stamped audio blocks into one gapless stream starting at `origin`."""

    def __init__(self, sample_rate: int, origin: float) -> None:
        self.sample_rate = sample_rate
        self.origin = origin
        self.position = 0

    def place(self, samples: np.ndarray, t_end: float) -> np.ndarray:
        start = int(round((t_end - self.origin) * self.sample_rate)) - samples.size
        gap = start - self.position
        if self.position == 0 and gap < 0:
            samples = samples[-gap:]  # audio from before the video started
        elif gap > _JITTER_S * self.sample_rate or (self.position == 0 and gap > 0):
            samples = np.concatenate([np.zeros(gap, dtype=np.float32), samples])
        elif gap < -_JITTER_S * self.sample_rate:
            samples = samples[-gap:]
        self.position += samples.size
        return samples


def list_screens() -> list[CaptureTarget]:
    primary = QGuiApplication.primaryScreen()
    screens = sorted(QGuiApplication.screens(), key=lambda s: s is not primary)
    targets = []
    for idx, screen in enumerate(screens, start=1):
        size = screen.geometry().size() * screen.devicePixelRatio()
        name = "Whole screen" if len(screens) == 1 else f"Screen {idx}"
        suffix = " (main)" if len(screens) > 1 and screen is primary else ""
        targets.append(CaptureTarget("screen", f"{name}{suffix}  ·  {size.width()}×{size.height()}", screen))
    return targets


def list_windows(limit: int = 20) -> list[CaptureTarget]:
    from PySide6.QtMultimedia import QWindowCapture

    targets = []
    for window in QWindowCapture.capturableWindows():
        title = window.description().strip()
        if window.isValid() and title and title not in {"WhisperLM", "Program Manager"}:
            targets.append(CaptureTarget("window", title, window))
    return targets[:limit]


class ScreenRecorder(QObject):
    """Owns one video recording at a time. Start from the GUI thread; feed audio from any thread."""

    _audio = Signal(object, float)
    _finish = Signal()

    def __init__(self, sample_rate: int = 16000, on_error: Callable[[str], None] | None = None) -> None:
        super().__init__()
        self.sample_rate = sample_rate
        self._on_error = on_error
        self._active = threading.Event()
        self._finishing = False
        self._pending: deque[tuple[int, np.ndarray]] = deque()
        self._timeline: AudioTimeline | None = None
        self._recorder: Any = None
        self._source: Any = None
        self._session: Any = None
        self._input: Any = None
        self._format: Any = None
        self._audio.connect(self._take_audio)
        self._finish.connect(self._begin_finish)

    @property
    def is_recording(self) -> bool:
        return self._active.is_set()

    def start(self, target: CaptureTarget, path: Path, quality: str = "balanced") -> bool:
        if self._active.is_set():
            return False
        from PySide6.QtMultimedia import (
            QAudioBufferInput,
            QAudioFormat,
            QMediaCaptureSession,
            QMediaFormat,
            QMediaRecorder,
            QScreenCapture,
            QWindowCapture,
        )

        fmt = QAudioFormat()
        fmt.setSampleRate(self.sample_rate)
        fmt.setChannelCount(1)
        fmt.setSampleFormat(QAudioFormat.SampleFormat.Int16)

        session = QMediaCaptureSession(self)
        if target.kind == "window":
            source = QWindowCapture(self)
            source.setWindow(target.handle)
            session.setWindowCapture(source)
        else:
            source = QScreenCapture(self)
            source.setScreen(target.handle)
            session.setScreenCapture(source)

        recorder = QMediaRecorder(self)
        media = QMediaFormat(QMediaFormat.FileFormat.MPEG4)
        media.setVideoCodec(QMediaFormat.VideoCodec.H264)
        media.setAudioCodec(QMediaFormat.AudioCodec.AAC)
        recorder.setMediaFormat(media)
        levels = QMediaRecorder.Quality
        recorder.setQuality(
            {"small": levels.LowQuality, "sharp": levels.VeryHighQuality}.get(quality, levels.NormalQuality)
        )
        recorder.setVideoFrameRate(30)
        recorder.setOutputLocation(QUrl.fromLocalFile(str(path)))
        audio_input = QAudioBufferInput(fmt, self)
        audio_input.readyToSendAudioBuffer.connect(self._pump)
        session.setAudioBufferInput(audio_input)
        session.setRecorder(recorder)
        source.errorOccurred.connect(lambda _e, msg: self._fail(msg))
        recorder.errorOccurred.connect(lambda _e, msg: self._fail(msg))
        recorder.recorderStateChanged.connect(self._on_state)

        self._pending.clear()
        self._finishing = False
        self._session, self._source, self._recorder = session, source, recorder
        self._input, self._format = audio_input, fmt
        source.setActive(True)
        self._timeline = AudioTimeline(self.sample_rate, time.monotonic() - VIDEO_LATENCY_S)
        self._active.set()
        recorder.record()
        return self._active.is_set()

    def feed(self, samples: np.ndarray, t_end: float) -> None:
        """Thread-safe: hand over mixed audio whose last sample was heard at monotonic `t_end`."""
        if self._active.is_set():
            self._audio.emit(samples.copy(), t_end)

    def finish(self) -> None:
        """Thread-safe: no more audio is coming, so close the file."""
        if self._active.is_set():
            self._finish.emit()

    def shutdown(self, timeout_ms: int = 8000) -> None:
        """Finish the file before the app exits, so the MP4 stays playable."""
        if not self._active.is_set():
            return
        # The worker's last audio and its finish request are already queued; run them in order.
        loop = QEventLoop()
        QTimer.singleShot(1500, self._begin_finish)
        poll = QTimer()
        poll.timeout.connect(lambda: None if self._active.is_set() else loop.quit())
        poll.start(30)
        QTimer.singleShot(timeout_ms, loop.quit)
        loop.exec()

    # --- GUI thread -----------------------------------------------------------------

    def _take_audio(self, samples: np.ndarray, t_end: float) -> None:
        if not self._active.is_set() or self._timeline is None:
            return
        block = self._timeline.place(samples, t_end)
        offset = self._timeline.position - block.size
        for i in range(0, block.size, _BUFFER_SAMPLES):
            self._pending.append((offset + i, block[i : i + _BUFFER_SAMPLES]))
        self._pump()

    def _pump(self) -> None:
        if not self._active.is_set():
            return
        from PySide6.QtMultimedia import QAudioBuffer

        while self._pending:
            offset, block = self._pending[0]
            pcm = (np.clip(block, -1.0, 1.0) * 32767.0).astype(np.int16).tobytes()
            start_us = int(offset * 1_000_000 / self.sample_rate)
            if not self._input.sendAudioBuffer(QAudioBuffer(pcm, self._format, start_us)):
                return  # queue full: readyToSendAudioBuffer calls back
            self._pending.popleft()
        if self._finishing:
            self._recorder.stop()

    def _begin_finish(self) -> None:
        if not self._active.is_set():
            return
        self._finishing = True
        self._pump()
        # Never hang on audio the encoder refuses to take.
        recorder = self._recorder
        QTimer.singleShot(2500, self, lambda: recorder.stop() if recorder is self._recorder else None)

    def _on_state(self, state: Any) -> None:
        if state == self._recorder.RecorderState.StoppedState:
            self._release()

    def _fail(self, message: str) -> None:
        """The window closed or the encoder failed: keep what was filmed; audio recording goes on."""
        if not self._active.is_set() or self._finishing:
            return
        logger.warning("Screen recording stopped early: %s", message)
        self._finishing = True
        self._pending.clear()
        if self._recorder.recorderState() == self._recorder.RecorderState.StoppedState:
            self._release()
        else:
            self._recorder.stop()
        if self._on_error is not None:
            self._on_error(message)

    def _release(self) -> None:
        if self._recorder is None:
            return
        self._active.clear()
        self._source.setActive(False)
        for obj in (self._recorder, self._input, self._source, self._session):
            obj.deleteLater()
        self._recorder = self._input = self._source = self._session = self._timeline = None
        self._pending.clear()
