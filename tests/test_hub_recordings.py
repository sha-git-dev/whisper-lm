"""Meetings page logic, waveforms, preview pictures and safe deletion."""

from __future__ import annotations

from pathlib import Path
import time
import wave

import numpy as np
import pytest
from PySide6.QtCore import QEventLoop, QTimer
from PySide6.QtWidgets import QApplication

from whisper_lm.hub.media import WAVE_BARS, PreviewMaker, measure_wave, preview_paths
from whisper_lm.hub.recordings import MeetingsController, first_words, parse_summary, parse_transcript
from whisper_lm.meetings import MeetingRecord, MeetingStore

SUMMARY = "Overview\nWe picked a launch date.\n\nKey Points\n• Budget is fine\n\nDecisions\nNone\n\nAction Items\n• Omar: send the invite"
TRANSCRIPT = "[00:02] You: Hello there.\n\n[00:09] Speaker 1: Hi. The ratio is 3:1.\n\n[311:09] Speaker 2: Bye."


def _record(mid: str, **fields) -> MeetingRecord:
    base = {"title": "Zoom Meeting", "app_name": "Zoom", "started_at": "2026-12-18 22:27", "status": "completed", "duration_seconds": 418}
    return MeetingRecord(id=mid, **{**base, **fields})


def _wav(path: Path, seconds: float = 2.0, loud_from: float = 1.0, rate: int = 16000) -> Path:
    t = np.arange(int(seconds * rate)) / rate
    samples = (np.sin(2 * np.pi * 220 * t) * np.where(t >= loud_from, 12000, 400)).astype(np.int16)
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes(samples.tobytes())
    return path


def _wait(done, seconds: float = 5.0) -> bool:
    loop, stop = QEventLoop(), time.monotonic() + seconds
    while not done() and time.monotonic() < stop:
        QTimer.singleShot(10, loop.quit)
        loop.exec()
    return bool(done())


class _Desk:
    def __init__(self, folder: Path) -> None:
        QApplication.instance() or QApplication([])
        self.folder = folder
        self.calls: list[tuple] = []
        self.auto = True
        self.page = MeetingsController(
            directory=lambda: folder,
            on_copy=lambda text: self.calls.append(("copy", text)),
            on_start=lambda: self.calls.append(("start",)),
            on_stop=lambda: self.calls.append(("stop",)),
            on_delete=lambda mid: self.calls.append(("delete", mid)),
            on_summarize=lambda mid: self.calls.append(("summarize", mid)),
            on_auto=self._auto,
            auto_enabled=lambda: self.auto,
        )

    def _auto(self, enabled: bool) -> None:
        self.auto = enabled
        self.calls.append(("auto", enabled))


@pytest.fixture
def desk(tmp_path: Path) -> _Desk:
    return _Desk(tmp_path)


def test_transcript_turns() -> None:
    turns = parse_transcript(TRANSCRIPT)
    assert [(t["stamp"], t["at"], t["who"], t["text"]) for t in turns] == [
        ("00:02", 2, "You", "Hello there."),
        ("00:09", 9, "Speaker 1", "Hi. The ratio is 3:1."),
        ("5:11:09", 18669, "Speaker 2", "Bye."),
    ]
    assert parse_transcript("No times here.\nSecond line")[1]["at"] == -1
    assert parse_transcript("[00:05] no speaker name")[0]["text"] == "no speaker name"
    assert parse_transcript("") == []
    assert len({t["key"] for t in turns}) == 3


def test_summary_parts() -> None:
    rows = parse_summary(SUMMARY)
    assert [r["kind"] for r in rows] == ["heading", "para", "heading", "bullet", "heading", "none", "heading", "bullet"]
    assert rows[3]["text"] == "Budget is fine" and rows[0]["text"] == "Overview"


def test_one_line_tells_meetings_apart() -> None:
    assert first_words(_record("a", summary=SUMMARY)) == "We picked a launch date."
    assert first_words(_record("a", raw_transcript=TRANSCRIPT)) == "Hello there."
    assert first_words(_record("a")) == ""
    assert first_words(_record("a", raw_transcript="[00:01] You: " + "word " * 80)).endswith("\u2026")


def test_finished_meeting_opens_on_its_summary_and_tabs_stick(desk: _Desk) -> None:
    desk.page.load([_record("a", summary=SUMMARY, raw_transcript=TRANSCRIPT), _record("b", raw_transcript=TRANSCRIPT)])
    assert desk.page.selected == "a" and desk.page.view == "summary"
    desk.page.show("raw")
    desk.page.load([_record("a", summary=SUMMARY, raw_transcript=TRANSCRIPT), _record("b", raw_transcript=TRANSCRIPT)])
    assert desk.page.view == "raw", "the chosen tab survives a refresh"
    desk.page.open("b")
    assert desk.page.view == "transcript", "another meeting decides for itself again"
    desk.page.open("a")
    assert desk.page.view == "summary"


def test_new_live_recording_opens_itself_once(desk: _Desk) -> None:
    started: list[bool] = []
    desk.page.liveStarted.connect(lambda: started.append(True))
    desk.page.load([_record("old", summary=SUMMARY)])
    live = _record("live", status="recording", duration_seconds=0, raw_transcript="[00:01] You: Hi.")
    desk.page.load([live, _record("old")])
    assert desk.page.selected == "live" and started == [True]
    assert desk.page.current["state"] == "live" and desk.page.current["canWrite"] is False
    desk.page.open("old")
    live.raw_transcript += "\n\n[00:04] You: More."
    desk.page.load([live, _record("old")])
    assert desk.page.selected == "old" and started == [True], "new words must not steal the page"


def test_live_text_grows_by_adding_rows(desk: _Desk) -> None:
    live = _record("live", status="recording", raw_transcript="[00:01] You: Hi.")
    desk.page.load([live])
    resets: list[bool] = []
    desk.page.lines.modelReset.connect(lambda: resets.append(True))
    live.raw_transcript += "\n\n[00:04] You: More."
    desk.page.load([live])
    assert desk.page.lines.count == 2 and resets == []


def test_search_covers_words_said_and_empty_result(desk: _Desk) -> None:
    desk.page.load([_record("a", raw_transcript="[00:01] You: pineapple"), _record("b", title="Budget", app_name="Teams")])
    desk.page.query = "PINEAPPLE"
    assert desk.page.list.keys == ["a"] and desk.page.selected == "a"
    desk.page.query = "teams"
    assert desk.page.list.keys == ["b"] and desk.page.selected == "b"
    desk.page.query = "nothing like this"
    assert desk.page.list.count == 0 and desk.page.selected == "" and desk.page.current == {} and desk.page.total == 2
    desk.page.query = ""
    assert desk.page.list.count == 2


def test_sound_video_and_neither(desk: _Desk, tmp_path: Path) -> None:
    _wav(tmp_path / "a.wav")
    (tmp_path / "v.mp4").write_bytes(b"x" * 2_000_000)
    _wav(tmp_path / "v.wav")
    (tmp_path / "empty.wav").write_bytes(b"R" * 44)
    (tmp_path / "live.wav").write_bytes(b"R" * 900)
    desk.page.load([_record(m) for m in ("a", "v", "empty", "none")] + [_record("live", status="recording")])
    found = {}
    for mid in ("a", "v", "empty", "none", "live"):
        desk.page.open(mid)
        found[mid] = (desk.page.current["media"], desk.page.current["source"].rsplit("/", 1)[-1])
    assert found == {"a": ("audio", "a.wav"), "v": ("video", "v.mp4"), "empty": ("", ""), "none": ("", ""), "live": ("", "")}
    desk.page.open("v")
    assert "2 MB" in desk.page.current["facts"] and "7 min" in desk.page.current["facts"]


def test_summary_request_shows_progress_until_the_app_answers(desk: _Desk) -> None:
    record = _record("a", raw_transcript=TRANSCRIPT)
    desk.page.load([record])
    assert desk.page.current["canWrite"]
    desk.page.writeSummary()
    assert desk.calls == [("summarize", "a")]
    assert desk.page.view == "summary" and desk.page.current["working"] and not desk.page.current["canWrite"]
    desk.page.writeSummary()
    assert len(desk.calls) == 1, "a second click does nothing"
    desk.page.set_status("summarizing", "Meeting")
    desk.page.load([_record("a", raw_transcript=TRANSCRIPT, status="summarizing")])
    assert desk.page.current["working"] == "Writing the summary"
    desk.page.load([_record("a", raw_transcript=TRANSCRIPT, summary=SUMMARY)])
    desk.page.set_status("idle", "")
    assert desk.page.current["working"] == "" and desk.page.current["hasSummary"] and desk.page.lines.count == 8


def test_failed_summary_request_gives_the_button_back(desk: _Desk) -> None:
    desk.page.load([_record("a", raw_transcript=TRANSCRIPT)])
    desk.page.writeSummary()
    desk.page.set_status("idle", "")
    assert desk.page.current["canWrite"] and desk.page.current["working"] == ""


def test_copy_matches_the_tab(desk: _Desk) -> None:
    desk.page.load([_record("a", summary=SUMMARY, raw_transcript="[00:01] You: um hi", cleaned_transcript="[00:01] You: Hi.")])
    desk.page.copy()
    desk.page.show("transcript")
    desk.page.copy()
    desk.page.show("raw")
    desk.page.copy()
    assert [text for _kind, text in desk.calls] == [SUMMARY, "[00:01] You: Hi.", "[00:01] You: um hi"]


def test_record_button_and_clock(desk: _Desk, monkeypatch) -> None:
    now = [100.0]
    monkeypatch.setattr("whisper_lm.hub.recordings.time.monotonic", lambda: now[0])
    desk.page.record()
    desk.page.set_status("recording", "Zoom")
    now[0] += 65
    assert desk.page.statusText == "Recording Zoom, 01:05"
    desk.page.set_status("summarizing", "Meeting")
    desk.page.set_status("recording", "Zoom")
    assert desk.page.statusText == "Recording Zoom, 01:05", "a summary written meanwhile must not restart the clock"
    desk.page.record()
    desk.page.set_status("idle", "")
    assert desk.calls == [("start",), ("stop",)] and desk.page.statusText == ""


def test_auto_detect_switch(desk: _Desk) -> None:
    desk.page.setAuto(False)
    desk.page.setAuto(False)
    assert desk.calls == [("auto", False)] and desk.page.auto is False


def test_delete_waits_until_the_player_lets_go(desk: _Desk, tmp_path: Path) -> None:
    path = _wav(tmp_path / "a.wav")
    desk.page.load([_record("a"), _record("b")])
    released: list[bool] = []
    desk.page.releaseMedia.connect(lambda: released.append(True))
    with path.open("rb"):
        desk.page.remove("a")
        assert released == [True] and desk.page.selected == "b" and desk.page.list.keys == ["b"]
        assert desk.calls == []
    assert _wait(lambda: desk.calls == [("delete", "a")])


def test_a_meeting_being_worked_on_cannot_be_deleted(desk: _Desk) -> None:
    desk.page.load([_record("a", status="cleaning"), _record("b", status="recording")])
    desk.page.remove("a")
    desk.page.remove("b")
    desk.page.remove("missing")
    assert desk.calls == [] and desk.page.list.count == 2


def test_line_being_said(desk: _Desk) -> None:
    desk.page.load([_record("a", raw_transcript="intro\n" + TRANSCRIPT)])
    assert [desk.page.lineAt(t) for t in (0.0, 2.0, 8.9, 9.0, 20000.0)] == [-1, 1, 1, 2, 3]


def test_waveform_shape_and_cache(tmp_path: Path) -> None:
    bars = measure_wave(_wav(tmp_path / "a.wav"))
    assert len(bars) == WAVE_BARS and max(bars) == 1.0
    assert max(bars[: WAVE_BARS // 2 - 2]) < 0.3 < min(bars[WAVE_BARS // 2 + 2 :])
    _wav(tmp_path / "quiet.wav", loud_from=99)
    with wave.open(str(tmp_path / "silent.wav"), "wb") as out:
        out.setnchannels(2)
        out.setsampwidth(2)
        out.setframerate(16000)
        out.writeframes(b"\0" * 64000)
    assert measure_wave(tmp_path / "silent.wav") == [0.0] * WAVE_BARS


def test_waveform_arrives_in_the_background(desk: _Desk, tmp_path: Path) -> None:
    _wav(tmp_path / "a.wav")
    desk.page.load([_record("a")])
    assert desk.page.wave == [], "nothing is read from disk before the page is opened"
    desk.page.opened()
    assert _wait(lambda: len(desk.page.wave) == WAVE_BARS)
    assert preview_paths(tmp_path, "a")[1].is_file()


def test_broken_sound_file_is_harmless(desk: _Desk, tmp_path: Path) -> None:
    (tmp_path / "a.wav").write_bytes(b"not a wav file at all, but longer than a header" * 4)
    desk.page.load([_record("a")])
    told: list[bool] = []
    desk.page.opened()
    desk.page.previewChanged.connect(lambda: told.append(True))
    assert desk.page.wave == []
    assert _wait(lambda: told)
    assert desk.page.wave == [] and not preview_paths(tmp_path, "a")[1].exists()


def test_store_deletes_the_previews_too(tmp_path: Path) -> None:
    store = MeetingStore(tmp_path)
    store.save(_record("a"))
    for path in preview_paths(tmp_path, "a"):
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(b"x")
    store.delete("a")
    assert not any(p.is_file() for p in tmp_path.rglob("*"))


def test_preview_maker_gives_up_on_a_bad_video(tmp_path: Path) -> None:
    QApplication.instance() or QApplication([])
    (tmp_path / "v.mp4").write_bytes(b"nope" * 200)
    maker = PreviewMaker()
    assert maker.poster("v", tmp_path / "v.mp4") == ""
    assert _wait(lambda: "v" in maker._failed, 15)
    assert maker.poster("v", tmp_path / "v.mp4") == "" and not maker._queue
