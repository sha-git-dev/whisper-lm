"""Meetings page: the list, the open meeting, its text, and where its sound and video are."""

from __future__ import annotations

from bisect import bisect_right
import logging
from pathlib import Path
import re
import subprocess
import sys
import time
from typing import Any, Callable

from PySide6.QtCore import Property, QObject, QTimer, QUrl, Signal, Slot
from PySide6.QtGui import QDesktopServices

from whisper_lm.hub.media import PreviewMaker
from whisper_lm.hub.models import RowsModel
from whisper_lm.hub.wording import display_text, friendly_app, friendly_length, friendly_moment, friendly_size
from whisper_lm.meetings import MeetingRecord, format_duration

_logger = logging.getLogger("whisper_lm")

VIEWS = ("summary", "transcript", "raw")
SUMMARY_HEADINGS = ("overview", "key points", "decisions", "action items")
_TURN_RE = re.compile(r"^\[(\d{1,4}(?::\d{2}){1,2})\]\s*(?:([^:\n\[\]]{1,40}):\s+)?(.*)$", re.DOTALL)
_BULLET_RE = re.compile(r"^\s*[\u2022*-]\s+")
_BUSY = {"cleaning": "Tidying up the transcript", "summarizing": "Writing the summary"}


def _seconds(stamp: str) -> int:
    total = 0
    for part in stamp.split(":"):
        total = total * 60 + int(part)
    return total


def parse_transcript(text: str) -> list[dict[str, Any]]:
    """Split a transcript into turns: when it was said, by whom, and what.

    Text without a time (the oldest meetings) becomes turns with ``at`` set to -1.
    """
    turns: list[dict[str, Any]] = []
    for line in text.splitlines():
        line = line.strip()
        if not line:
            continue
        match = _TURN_RE.match(line)
        if match is None:
            turns.append({"kind": "say", "stamp": "", "at": -1, "who": "", "text": display_text(line)})
            continue
        at = _seconds(match.group(1))
        turns.append(
            {
                "kind": "say",
                "stamp": format_duration(at),
                "at": at,
                "who": match.group(2) or "",
                "text": display_text(match.group(3).strip()),
            }
        )
    return [{"key": f"t{i}", **turn} for i, turn in enumerate(turns)]


def parse_summary(text: str) -> list[dict[str, Any]]:
    """Split a summary into headings, bullets, paragraphs and "none" (an empty section)."""
    rows: list[dict[str, Any]] = []
    for line in text.splitlines():
        line = line.strip()
        if not line:
            continue
        if line.rstrip(":").lower() in SUMMARY_HEADINGS:
            kind, body = "heading", line.rstrip(":")
        elif _BULLET_RE.match(line):
            kind, body = "bullet", _BULLET_RE.sub("", line)
        else:
            kind, body = "none" if line.lower().strip(".") in {"none", "n/a"} else "para", line
        rows.append({"kind": kind, "stamp": "", "at": -1, "who": "", "text": display_text(body)})
    return [{"key": f"s{i}", **row} for i, row in enumerate(rows)]


def first_words(record: MeetingRecord, limit: int = 120) -> str:
    """One line that tells meetings with the same title apart."""
    for row in parse_summary(record.summary):
        if row["kind"] in {"para", "bullet"}:
            return _shorten(row["text"], limit)
    for row in parse_transcript(record.display_transcript[:2000]):
        if row["text"]:
            return _shorten(row["text"], limit)
    return ""


def _shorten(text: str, limit: int) -> str:
    return text if len(text) <= limit else text[: limit - 1].rsplit(" ", 1)[0] + "\u2026"


class MeetingsController(QObject):
    """Keeps the same rules the page always had: a new live recording opens itself, a finished meeting
    opens on its summary, and choosing a tab sticks until another meeting is opened."""

    listChanged = Signal()
    currentChanged = Signal()
    previewChanged = Signal()
    statusChanged = Signal()
    autoChanged = Signal()
    liveStarted = Signal()
    releaseMedia = Signal()  # the page must close its player before the files can go

    def __init__(
        self,
        directory: Callable[[], Path],
        on_copy: Callable[[str], None],
        on_start: Callable[[], None],
        on_stop: Callable[[], None],
        on_delete: Callable[[str], None],
        on_summarize: Callable[[str], None],
        on_auto: Callable[[bool], None],
        auto_enabled: Callable[[], bool],
        parent: QObject | None = None,
    ) -> None:
        super().__init__(parent)
        self._directory = directory
        self._on_copy = on_copy
        self._on_start = on_start
        self._on_stop = on_stop
        self._on_delete = on_delete
        self._on_summarize = on_summarize
        self._on_auto = on_auto
        self._auto_enabled = auto_enabled

        self._records: list[MeetingRecord] = []
        self._query = ""
        self._selected = ""
        self._live_id = ""
        self._view = "transcript"
        self._chosen_view = ""  # "" = let the meeting decide
        self._asked_summary = ""  # waiting for the app to pick up a summary request
        self._opened = False
        self._current: dict[str, Any] = {}
        self._times: list[int] = []
        self._time_rows: list[int] = []
        self._status = "idle"
        self._status_label = ""
        self._started_at: float | None = None

        self._list = RowsModel(("key", "title", "when", "length", "snippet", "state", "media", "thumb"), parent=self)
        self._lines = RowsModel(("key", "kind", "stamp", "at", "who", "text"), parent=self)
        self._previews = PreviewMaker(self)
        self._previews.waveReady.connect(self._on_wave_ready)
        self._previews.posterReady.connect(self._on_poster_ready)
        self._clock = QTimer(self)
        self._clock.setInterval(1000)
        self._clock.timeout.connect(self.statusChanged)

    # --- data coming in ---

    def load(self, records: list[MeetingRecord]) -> None:
        self._records = list(records)
        live = next((record for record in self._records if record.status == "recording"), None)
        started = live is not None and live.id != self._live_id
        self._live_id = live.id if live is not None else ""
        if started:
            self._select(live.id)
            self._started_at = time.monotonic()
        if self._asked_summary and (self._status == "summarizing" or self._record(self._asked_summary) is None):
            self._asked_summary = ""
        self._refresh()
        if started:
            self.liveStarted.emit()

    def set_status(self, state: str, label: str) -> None:
        """Called when a recording starts or stops, or the text is being worked on."""
        if state == "recording":
            # A summary written meanwhile changes the state and back, which must not restart the clock.
            if self._started_at is None:
                self._started_at = time.monotonic()
            self._clock.start()
        else:
            self._clock.stop()
            if state == "idle":
                self._started_at = None
        self._status, self._status_label = state, label
        if state == "idle" and self._asked_summary:
            self._asked_summary = ""
            self._show_current()
        self.statusChanged.emit()

    def sync(self) -> None:
        self.autoChanged.emit()

    def close(self) -> None:
        self._previews.close()

    # --- the list ---

    def _refresh(self) -> None:
        visible = [record for record in self._records if self._matches(record)]
        if not any(record.id == self._selected for record in visible):
            self._select(visible[0].id if visible else "")
        self._list.set_rows(self._list_row(record) for record in visible)
        self.listChanged.emit()
        self._show_current()

    def _matches(self, record: MeetingRecord) -> bool:
        if not self._query:
            return True
        haystack = (
            f"{record.title} {record.app_name} {record.started_at} {friendly_moment(record.started_at)} "
            f"{record.summary} {record.raw_transcript} {record.cleaned_transcript}"
        )
        return self._query in haystack.lower()

    def _list_row(self, record: MeetingRecord) -> dict[str, Any]:
        state = self._state(record)
        media, path = self._media(record)
        return {
            "key": record.id,
            "title": record.title or "Meeting",
            "when": friendly_moment(record.started_at),
            "length": "" if state == "live" else friendly_length(record.duration_seconds),
            "snippet": first_words(record),
            "state": state,
            "media": media,
            "thumb": self._previews.poster(record.id, path) if media == "video" and self._opened else "",
        }

    @staticmethod
    def _state(record: MeetingRecord) -> str:
        return {"recording": "live", "cleaning": "busy", "summarizing": "busy"}.get(record.status, "done")

    def _record(self, meeting_id: str) -> MeetingRecord | None:
        return next((record for record in self._records if record.id == meeting_id), None)

    # --- files ---

    def _audio_path(self, record: MeetingRecord) -> Path | None:
        name = Path(record.audio_file).name if record.audio_file else f"{record.id}.wav"
        return self._usable(self._directory() / name, 44)  # 44 bytes is a WAV header with no sound

    def _video_path(self, record: MeetingRecord) -> Path | None:
        return self._usable(self._directory() / f"{record.id}.mp4", 0)

    @staticmethod
    def _usable(path: Path, header: int) -> Path | None:
        try:
            return path if path.is_file() and path.stat().st_size > header else None
        except OSError:
            return None

    def _media(self, record: MeetingRecord) -> tuple[str, Path | None]:
        if record.status == "recording":
            return "", None  # the file is still being written
        video = self._video_path(record)
        if video is not None:
            return "video", video
        audio = self._audio_path(record)
        return ("audio", audio) if audio is not None else ("", None)

    # --- the open meeting ---

    def _select(self, meeting_id: str) -> None:
        if meeting_id != self._selected:
            self._selected = meeting_id
            self._chosen_view = ""

    def _show_current(self) -> None:
        record = self._record(self._selected)
        if record is None:
            self._current, self._times, self._time_rows = {}, [], []
            self._lines.set_rows([])
            self.currentChanged.emit()
            self.previewChanged.emit()
            return
        done = record.status not in {"recording", "cleaning", "summarizing"}
        if self._chosen_view:
            self._view = self._chosen_view
        else:
            self._view = "summary" if done and record.summary.strip() else "transcript"

        state = self._state(record)
        waiting = record.id == self._asked_summary
        media, path = self._media(record)
        facts = [friendly_moment(record.started_at)]
        if state == "live":
            facts.append("recording now")
        elif record.duration_seconds:
            facts.append(friendly_length(record.duration_seconds))
        app = friendly_app(record.app_name)
        if app and app.lower() not in record.title.lower() and app not in {"Manual", "Screen", "App window"}:
            facts.insert(0, app)
        if media == "video":
            facts.append(friendly_size(path.stat().st_size))
        self._current = {
            "id": record.id,
            "title": record.title or "Meeting",
            "facts": " \u00b7 ".join(facts),
            "state": state,
            "working": "Writing the summary" if waiting else _BUSY.get(record.status, ""),
            "media": media,
            "source": QUrl.fromLocalFile(str(path)).toString() if path is not None else "",
            "seconds": record.duration_seconds,
            "hasSummary": bool(record.summary.strip()),
            "hasText": bool(record.display_transcript),
            "canWrite": state == "done" and not waiting and bool(record.display_transcript),
        }
        self._fill_lines(record)
        self.currentChanged.emit()
        self.previewChanged.emit()

    def _fill_lines(self, record: MeetingRecord) -> None:
        if self._view == "summary":
            rows = parse_summary(record.summary)
        else:
            rows = parse_transcript(record.raw_transcript if self._view == "raw" else record.display_transcript)
        self._lines.set_rows({"key": f"{record.id}/{self._view}/{row['key']}", **_rest(row)} for row in rows)
        timed = [(row["at"], i) for i, row in enumerate(rows) if row["at"] >= 0]
        self._times = [at for at, _i in timed]
        self._time_rows = [i for _at, i in timed]

    def _on_wave_ready(self, meeting_id: str) -> None:
        if meeting_id == self._selected:
            self.previewChanged.emit()

    def _on_poster_ready(self, meeting_id: str) -> None:
        self._list.set_rows(self._list_row(record) for record in self._records if self._matches(record))
        if meeting_id == self._selected:
            self.previewChanged.emit()

    # --- what the page shows ---

    @Property(QObject, constant=True)
    def list(self) -> RowsModel:
        return self._list

    @Property(QObject, constant=True)
    def lines(self) -> RowsModel:
        return self._lines

    @Property(int, notify=listChanged)
    def total(self) -> int:
        return len(self._records)

    @Property(str, notify=currentChanged)
    def selected(self) -> str:
        return self._selected

    @Property("QVariantMap", notify=currentChanged)
    def current(self) -> dict[str, Any]:
        return self._current

    @Property(str, notify=currentChanged)
    def view(self) -> str:
        return self._view

    @Property(str, notify=previewChanged)
    def poster(self) -> str:
        record = self._record(self._selected)
        media, path = self._media(record) if record is not None else ("", None)
        return self._previews.poster(record.id, path) if media == "video" and self._opened else ""

    @Property("QVariantList", notify=previewChanged)
    def wave(self) -> list[float]:
        record = self._record(self._selected)
        media, path = self._media(record) if record is not None else ("", None)
        return self._previews.wave(record.id, path) if media == "audio" and self._opened else []

    @Property(str, notify=statusChanged)
    def status(self) -> str:
        return self._status

    @Property(str, notify=statusChanged)
    def statusText(self) -> str:
        if self._status == "recording":
            elapsed = format_duration(int(time.monotonic() - (self._started_at or time.monotonic())))
            return f"Recording {friendly_app(self._status_label) or 'a meeting'}, {elapsed}"
        return _BUSY.get(self._status, "")

    @Property(bool, notify=autoChanged)
    def auto(self) -> bool:
        return self._auto_enabled()

    def _get_query(self) -> str:
        return self._query

    def _set_query(self, text: str) -> None:
        cleaned = text.strip().lower()
        if cleaned != self._query:
            self._query = cleaned
            self._refresh()

    query = Property(str, _get_query, _set_query, notify=listChanged)

    # --- what the page does ---

    @Slot()
    def opened(self) -> None:
        """The page is on screen for the first time, so previews are worth making now."""
        if not self._opened:
            self._opened = True
            self._refresh()

    @Slot(str)
    def open(self, meeting_id: str) -> None:
        if self._record(meeting_id) is not None:
            self._select(meeting_id)
            self._show_current()

    @Slot(str)
    def show(self, view: str) -> None:
        if view in VIEWS and self._selected:
            self._chosen_view = view
            self._show_current()

    @Slot()
    def record(self) -> None:
        if self._status == "recording":
            self._on_stop()
        else:
            self._on_start()

    @Slot(bool)
    def setAuto(self, enabled: bool) -> None:
        if enabled != self._auto_enabled():
            self._on_auto(enabled)
            self.autoChanged.emit()

    @Slot(result=str)
    def copy(self) -> str:
        """Copy the text on screen. Returns what was copied so the page can say so."""
        record = self._record(self._selected)
        if record is None:
            return ""
        text = {"summary": record.summary, "raw": record.raw_transcript}.get(self._view, record.display_transcript)
        if text.strip():
            self._on_copy(text.strip())
        return text.strip()

    @Slot()
    def writeSummary(self) -> None:
        if self._current.get("canWrite"):
            self._asked_summary = self._selected
            self._chosen_view = "summary"
            self._show_current()
            self._on_summarize(self._selected)

    @Slot(str)
    def remove(self, meeting_id: str) -> None:
        """Delete a meeting and its files, once nothing is playing them."""
        record = self._record(meeting_id)
        if record is None or self._state(record) != "done":
            return  # the app is still writing to it
        files = [path for path in (self._video_path(record), self._audio_path(record)) if path is not None]
        self.releaseMedia.emit()
        self._previews.forget(meeting_id)
        self._records = [item for item in self._records if item.id != meeting_id]
        self._refresh()
        self._delete_when_free(meeting_id, files, tries=20)

    def _delete_when_free(self, meeting_id: str, files: list[Path], tries: int) -> None:
        if tries > 0 and any(_in_use(path) for path in files):
            QTimer.singleShot(100, lambda: self._delete_when_free(meeting_id, files, tries - 1))
            return
        try:
            self._on_delete(meeting_id)
        except OSError as exc:
            _logger.warning("Could not delete meeting files: %s", exc)

    @Slot()
    def reveal(self) -> None:
        """Show the recording in File Explorer."""
        record = self._record(self._selected)
        path = self._media(record)[1] if record is not None else None
        if path is None:
            return
        if sys.platform == "win32":
            try:
                subprocess.Popen(["explorer", "/select,", str(path)])
                return
            except OSError:
                pass
        QDesktopServices.openUrl(QUrl.fromLocalFile(str(path.parent)))

    @Slot(float, result=int)
    def lineAt(self, seconds: float) -> int:
        """Row that was being said at *seconds*, or -1."""
        spot = bisect_right(self._times, seconds) - 1
        return self._time_rows[spot] if spot >= 0 else -1


def _rest(row: dict[str, Any]) -> dict[str, Any]:
    return {name: value for name, value in row.items() if name != "key"}


def _in_use(path: Path) -> bool:
    """Whether another handle (a player that is still closing) would block deleting *path*."""
    if sys.platform != "win32" or not path.exists():
        return False
    try:
        path.rename(path)
        return False
    except OSError:
        return True
