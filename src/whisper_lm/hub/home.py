"""Home page: past dictations, search and the numbers at the top."""

from __future__ import annotations

from datetime import datetime, timedelta
from typing import Any, Callable

from PySide6.QtCore import Property, QObject, Signal, Slot

from whisper_lm.history import HistoryEntry, date_category_label, matches_time_filter, parse_entry_date
from whisper_lm.hub.models import RowsModel
from whisper_lm.hub.wording import clock_from, copy_text, display_text, friendly_app, friendly_day

ACTIVITY_DAYS = 30
RANGES = ("all", "today", "week", "month", "older")


class HistoryController(QObject):
    """Holds every dictation, newest first, and the filtered rows the page shows."""

    statsChanged = Signal()
    filterChanged = Signal()

    def __init__(
        self,
        on_copy: Callable[[str], None],
        on_clear: Callable[[], None],
        parent: QObject | None = None,
    ) -> None:
        super().__init__(parent)
        self._on_copy = on_copy
        self._on_clear = on_clear
        self._entries: list[HistoryEntry] = []
        self._word_counts: dict[str, int] = {}
        self._query = ""
        self._range = "all"
        self._rows = RowsModel(("key", "text", "when", "app", "bucket"), parent=self)

    # --- data coming in ---

    def load(self, entries: list[HistoryEntry]) -> None:
        self._entries = list(entries)
        self._word_counts.clear()
        self._refresh()

    def add(self, entry: HistoryEntry) -> None:
        self._entries.insert(0, entry)
        self._refresh()

    def _refresh(self) -> None:
        self._show_matches()
        self.statsChanged.emit()

    def _show_matches(self) -> None:
        self._rows.set_rows(self._row(entry) for entry in self._entries if self._matches(entry))
        self.filterChanged.emit()

    def _matches(self, entry: HistoryEntry) -> bool:
        if not matches_time_filter(entry.date, self._range):
            return False
        if not self._query:
            return True
        haystack = (
            f"{entry.cleaned_text} {entry.raw_text} {entry.app_name} {friendly_app(entry.app_name)} "
            f"{entry.date} {date_category_label(entry.date)}"
        )
        return self._query in haystack.lower()

    @staticmethod
    def _row(entry: HistoryEntry) -> dict[str, Any]:
        day = parse_entry_date(entry.date)
        time_label = clock_from(entry.timestamp)
        near = day is None or (datetime.now().date() - day).days <= 1
        return {
            "key": entry.id,
            "text": display_text(entry.cleaned_text),
            # The heading above the row already says Today or Yesterday.
            "when": time_label if near else f"{friendly_day(day)}, {time_label}",
            "app": friendly_app(entry.app_name),
            "bucket": date_category_label(entry.date),
        }

    # --- what the page shows ---

    @Property(QObject, constant=True)
    def rows(self) -> RowsModel:
        return self._rows

    @Property(int, notify=statsChanged)
    def total(self) -> int:
        return len(self._entries)

    @Property(int, notify=filterChanged)
    def matching(self) -> int:
        return self._rows.count

    @Property(int, notify=statsChanged)
    def words(self) -> int:
        return sum(self._words_in(entry) for entry in self._entries)

    @Property(int, notify=statsChanged)
    def days(self) -> int:
        return len({entry.date for entry in self._entries if entry.date})

    @Property(str, notify=statsChanged)
    def since(self) -> str:
        """Day of the first dictation, such as '14 November'."""
        days = [day for day in (parse_entry_date(entry.date) for entry in self._entries) if day]
        if not days:
            return ""
        first = min(days)
        year = "" if first.year == datetime.now().year else f" {first.year}"
        return f"{first.day} {first.strftime('%B')}{year}"

    @Property("QVariantList", notify=statsChanged)
    def activity(self) -> list[dict[str, Any]]:
        """Words per day for the last 30 days, oldest first. ``share`` is relative to the busiest day."""
        today = datetime.now().date()
        totals: dict[str, int] = {}
        for entry in self._entries:
            totals[entry.date[:10]] = totals.get(entry.date[:10], 0) + self._words_in(entry)
        days = [today - timedelta(days=back) for back in range(ACTIVITY_DAYS - 1, -1, -1)]
        counts = [totals.get(day.isoformat(), 0) for day in days]
        top = max(counts) or 1
        return [
            {"day": friendly_day(day, today), "words": count, "share": count / top}
            for day, count in zip(days, counts)
        ]

    def _words_in(self, entry: HistoryEntry) -> int:
        count = self._word_counts.get(entry.id)
        if count is None:
            count = self._word_counts[entry.id] = len(entry.cleaned_text.split())
        return count

    # --- what the page does ---

    def _get_query(self) -> str:
        return self._query

    def _set_query(self, text: str) -> None:
        cleaned = text.strip().lower()
        if cleaned != self._query:
            self._query = cleaned
            self._show_matches()

    query = Property(str, _get_query, _set_query, notify=filterChanged)

    def _get_range(self) -> str:
        return self._range

    def _set_range(self, key: str) -> None:
        if key in RANGES and key != self._range:
            self._range = key
            self._show_matches()

    range = Property(str, _get_range, _set_range, notify=filterChanged)

    @Slot(str)
    def copy(self, key: str) -> None:
        entry = next((item for item in self._entries if item.id == key), None)
        if entry is not None:
            self._on_copy(copy_text(entry.cleaned_text))

    @Slot()
    def clear(self) -> None:
        self._entries.clear()
        self._word_counts.clear()
        self._on_clear()
        self._refresh()
