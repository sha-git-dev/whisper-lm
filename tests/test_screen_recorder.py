"""Screen recording: audio placement on the video timeline, the record menu, and stored files."""

import numpy as np
from PySide6.QtWidgets import QApplication

from whisper_lm.meetings import MeetingRecord, MeetingStore
from whisper_lm.screen_recorder import AudioTimeline, CaptureTarget, ScreenRecorder
from whisper_lm.ui import build_record_menu

SR = 16000


def _tone(seconds: float) -> np.ndarray:
    return np.ones(int(SR * seconds), dtype=np.float32)


def test_timeline_trims_audio_from_before_the_video() -> None:
    line = AudioTimeline(SR, origin=100.0)
    assert line.place(_tone(1.0), t_end=100.4).size == int(SR * 0.4)


def test_timeline_fills_dropped_silence_and_never_drifts() -> None:
    line = AudioTimeline(SR, origin=0.0)
    line.place(_tone(1.0), t_end=1.0)
    line.place(np.empty(0, dtype=np.float32), t_end=2.0)  # the mixer drops silent stretches
    out = line.place(_tone(1.0), t_end=4.0)
    assert line.position == 4 * SR
    assert not out[: SR - 1].any() and out[-SR:].all()


def test_timeline_ignores_small_jitter() -> None:
    line = AudioTimeline(SR, origin=0.0)
    line.place(_tone(1.0), t_end=1.0)
    assert line.place(_tone(1.0), t_end=2.05).size == SR


def test_record_menu_offers_audio_first_then_video() -> None:
    QApplication.instance() or QApplication([])
    picked: list = []
    screen = CaptureTarget("screen", "Whole screen", None)
    window = CaptureTarget("window", "Notes & Ideas", None)
    menu = build_record_menu(
        [screen], [window], "balanced", lambda: picked.append("audio"), picked.append, picked.append
    )
    actions = menu.actions()
    assert actions[0].text() == "Audio only" and menu.defaultAction() is actions[0]
    actions[0].trigger()
    next(a for a in actions if a.text() == "Whole screen").trigger()
    submenus = {a.text(): a.menu() for a in actions if a.menu()}
    submenus["App window"].actions()[0].trigger()
    submenus["Video quality"].actions()[2].trigger()
    assert picked == ["audio", screen, window, "sharp"]


def test_idle_recorder_ignores_audio_and_finish() -> None:
    QApplication.instance() or QApplication([])
    recorder = ScreenRecorder()
    recorder.feed(_tone(0.1), 1.0)
    recorder.finish()
    recorder.shutdown()
    assert not recorder.is_recording


def test_deleting_a_recording_removes_its_video(tmp_path) -> None:
    store = MeetingStore(tmp_path)
    record = MeetingRecord(id="r1", title="T", app_name="Screen", started_at="2026-12-18 12:00")
    store.save(record)
    store.video_path(record).write_bytes(b"video")
    store.delete("r1")
    assert not list(tmp_path.iterdir())
