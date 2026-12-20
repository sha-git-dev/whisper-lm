"""Home page logic: search, filters, numbers and wording."""

from __future__ import annotations

from datetime import date, datetime, timedelta

import pytest
from PySide6.QtWidgets import QApplication

from whisper_lm.history import HistoryEntry
from whisper_lm.hub import wording
from whisper_lm.hub.home import HistoryController


def _entry(text: str, days_ago: int = 0, app: str = "chrome.exe", at: str = "14:05:10", raw: str = "") -> HistoryEntry:
    day = (datetime.now().date() - timedelta(days=days_ago)).isoformat()
    return HistoryEntry(timestamp=at, app_name=app, raw_text=raw or text, cleaned_text=text, detected_language="en", date=day)


@pytest.fixture
def home() -> HistoryController:
    QApplication.instance() or QApplication([])
    controller = HistoryController(on_copy=lambda _t: None, on_clear=lambda: None)
    controller.load(
        [
            _entry("Ship the glass theme today"),
            _entry("Call Nadia about the invoice", days_ago=1, app="WhatsApp.Root.exe"),
            _entry("Notes from the design review", days_ago=5, app="Code.exe", raw="um notes from the review"),
            _entry("An old thought", days_ago=70, app=""),
        ]
    )
    return controller


def _texts(home: HistoryController) -> list[str]:
    return [row["text"] for row in home.rows.rows]


def test_numbers(home: HistoryController) -> None:
    assert home.total == 4 and home.matching == 4
    assert home.words == 5 + 5 + 5 + 3
    assert home.days == 4
    activity = home.activity
    assert len(activity) == 30 and activity[-1]["day"] == "Today" and activity[-1]["words"] == 5
    assert activity[-1]["share"] == 1.0 and activity[0]["words"] == 0


def test_empty_history_has_no_division_by_zero() -> None:
    QApplication.instance() or QApplication([])
    empty = HistoryController(on_copy=lambda _t: None, on_clear=lambda: None)
    assert empty.words == 0 and empty.since == "" and len(empty.activity) == 30


@pytest.mark.parametrize(
    ("key", "expected"),
    [("all", 4), ("today", 1), ("week", 3), ("month", 3), ("older", 1)],
)
def test_time_ranges(home: HistoryController, key: str, expected: int) -> None:
    home.range = key
    assert home.matching == expected and home.range == key


def test_search_covers_text_raw_words_app_and_date(home: HistoryController) -> None:
    for query, expected in {
        "GLASS": ["Ship the glass theme today"],
        "um notes": ["Notes from the design review"],
        "whatsapp": ["Call Nadia about the invoice"],
        "vs code": ["Notes from the design review"],
        "yesterday": ["Call Nadia about the invoice"],
        "zzz": [],
    }.items():
        home.query = query
        assert _texts(home) == expected, query
    home.query = ""
    assert home.matching == 4


def test_new_dictation_goes_on_top_and_filters_still_apply(home: HistoryController) -> None:
    home.add(_entry("Fresh one"))
    assert _texts(home)[0] == "Fresh one" and home.total == 5
    home.query = "invoice"
    home.add(_entry("Does not match"))
    assert _texts(home) == ["Call Nadia about the invoice"] and home.total == 6


def test_copy_gives_the_clean_text_without_the_direction_mark() -> None:
    QApplication.instance() or QApplication([])
    copied: list[str] = []
    home = HistoryController(on_copy=copied.append, on_clear=lambda: None)
    home.load([_entry("مرحبا this is mostly English text")])
    row = home.rows.rows[0]
    assert row["text"].startswith("\u200e")
    home.copy(row["key"])
    home.copy("unknown")
    assert copied == ["مرحبا this is mostly English text"]


def test_clear_empties_the_page_and_tells_the_app() -> None:
    QApplication.instance() or QApplication([])
    cleared: list[bool] = []
    home = HistoryController(on_copy=lambda _t: None, on_clear=lambda: cleared.append(True))
    home.load([_entry("a"), _entry("b")])
    home.clear()
    assert cleared == [True] and home.total == home.matching == home.words == 0


def test_wording() -> None:
    assert wording.friendly_app("WhatsApp.Root.exe") == "WhatsApp"
    assert wording.friendly_app("T3 Code (Beta).exe") == "T3 Code (Beta)"
    assert wording.friendly_app("claude.exe") == "Claude"
    assert wording.friendly_app("WINWORD.EXE") == "Word"
    assert wording.friendly_app("") == ""
    assert wording.friendly_length(7) == "7 sec"
    assert wording.friendly_length(418) == "7 min"
    assert wording.friendly_length(18669) == "5 h 11 min"
    assert wording.friendly_length(3600) == "1 h"
    assert wording.friendly_size(325_400_000) == "325 MB" and wording.friendly_size(1_240_000_000) == "1.2 GB"
    today = date(2026, 12, 19)
    assert wording.friendly_day(date(2026, 12, 18), today) == "Yesterday"
    assert wording.friendly_day(date(2026, 12, 15), today) == "Tue 15 Dec"
    assert wording.friendly_day(date(2025, 12, 15), today) == "Mon 15 Dec 2025"
    assert wording.friendly_moment("2026-12-18 22:27", today).startswith("Yesterday, ")
    assert wording.friendly_moment("not a date", today) == "not a date"
    assert wording.friendly_hotkey("ctrl+win") == "Ctrl + Win" and wording.friendly_hotkey("right_ctrl") == "Right Ctrl"
    assert wording.plural(1, "word") == "1 word" and wording.plural(4766, "word") == "4,766 words"
    assert wording.clock_from("junk") == "junk" and wording.clock_from("99:99") == "99:99"
