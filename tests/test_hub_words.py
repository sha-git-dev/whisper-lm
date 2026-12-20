"""Dictionary logic: Yes puts a word on top, No hides it, and nothing else on the page moves."""

from __future__ import annotations

from dataclasses import replace

import pytest
from PySide6.QtWidgets import QApplication

from whisper_lm.config import AppConfig
from whisper_lm.hub.words import WordsController


class _Desk:
    """Stands in for the app: holds the settings and counts saves."""

    def __init__(self, **fields) -> None:
        QApplication.instance() or QApplication([])
        self.config = AppConfig(**fields)
        self.saves = 0
        self.relearned = 0
        self.words = WordsController(lambda: self.config, self._save, self._relearn)
        self.words.sync()
        self.resets: list[str] = []
        self.words.words.modelReset.connect(lambda: self.resets.append("words"))
        self.words.suggestions.modelReset.connect(lambda: self.resets.append("suggestions"))

    def _save(self, **changes) -> None:
        self.config = replace(self.config, **changes)
        self.saves += 1

    def _relearn(self) -> None:
        self.relearned += 1

    @property
    def mine(self) -> list[str]:
        return [row["term"] for row in self.words.words.rows]

    @property
    def offered(self) -> list[str]:
        return [row["term"] for row in self.words.suggestions.rows]


@pytest.fixture
def desk() -> _Desk:
    return _Desk(
        custom_dictionary=["Figma", "Okta"],
        auto_dictionary=["Vercel", "okta", "Supabase", "Looker", "Claude"],
        auto_dictionary_dismissed=["looker"],
    )


def test_words_already_mine_or_refused_are_not_suggested(desk: _Desk) -> None:
    assert desk.mine == ["Figma", "Okta"]
    assert desk.offered == ["Vercel", "Supabase", "Claude"]


def test_yes_puts_the_word_on_top_without_rebuilding_either_list(desk: _Desk) -> None:
    desk.words.accept("supabase")
    assert desk.mine == ["Supabase", "Figma", "Okta"]
    assert desk.offered == ["Vercel", "Claude"]
    assert desk.config.custom_dictionary[0] == "Supabase"
    assert desk.saves == 1 and desk.resets == []


def test_new_words_are_first_in_the_prompt_whisper_gets() -> None:
    """Whisper only sees the first 24 or 30 terms, so a word added at the end would do nothing."""
    desk = _Desk(custom_dictionary=[f"Term{i}" for i in range(60)], auto_dictionary=["Vercel"])
    desk.words.accept("vercel")
    assert "Vercel" in desk.config.build_whisper_prompt()


def test_no_hides_the_word_for_good_and_undo_puts_it_back_in_place(desk: _Desk) -> None:
    said: list[str] = []
    desk.words.undoable.connect(said.append)
    desk.words.dismiss("supabase")
    assert desk.offered == ["Vercel", "Claude"]
    assert "Supabase" in desk.config.auto_dictionary_dismissed
    assert said == ["Won't suggest Supabase again"]
    desk.words.learned(["Supabase", "Vercel", "Claude"])  # a learner that started before the No
    assert desk.offered == ["Vercel", "Claude"]
    desk.words.undo()
    assert desk.offered == ["Vercel", "Supabase", "Claude"]
    assert "Supabase" not in desk.config.auto_dictionary_dismissed
    desk.words.undo()  # nothing left to undo
    assert desk.offered == ["Vercel", "Supabase", "Claude"]


def test_learning_again_keeps_the_order_on_screen_and_adds_news_last(desk: _Desk) -> None:
    desk.words.learned(["Nadia", "Claude", "Vercel", "Supabase"])
    assert desk.offered == ["Vercel", "Supabase", "Claude", "Nadia"]
    assert desk.resets == []


def test_remove_and_undo_restore_the_same_place(desk: _Desk) -> None:
    desk.words.add("Nadia")
    desk.words.remove("figma")
    assert desk.mine == ["Nadia", "Okta"]
    desk.words.undo()
    assert desk.mine == ["Nadia", "Figma", "Okta"]


def test_typed_words(desk: _Desk) -> None:
    assert desk.words.add("   ") == {"result": "empty", "key": ""}
    assert desk.words.add("Figma") == {"result": "exists", "key": "figma"}
    assert desk.saves == 0
    assert desk.words.add("  Power   BI ") == {"result": "added", "key": "power bi"}
    assert desk.mine[0] == "Power BI"
    assert desk.words.add("Nadia, Omar\nSTEPSHARE")["key"] == "nadia"
    assert desk.mine[:4] == ["Nadia", "Omar", "STEPSHARE", "Power BI"]
    assert desk.saves == 2


def test_a_new_spelling_replaces_the_old_one(desk: _Desk) -> None:
    desk.words.add("OKTA")
    assert desk.mine == ["OKTA", "Figma"]


def test_switching_suggestions_off_and_learning_state(desk: _Desk) -> None:
    desk.words.setEnabled(False)
    assert desk.offered == [] and not desk.words.enabled
    desk.words.setEnabled(True)
    assert desk.offered == ["Vercel", "Supabase", "Claude"]
    desk.words.relearn()
    assert desk.words.learning and desk.relearned == 1
    desk.words.learned(["Vercel"])
    assert not desk.words.learning and desk.offered == ["Vercel"]


def test_unknown_words_are_ignored(desk: _Desk) -> None:
    desk.words.accept("nope")
    desk.words.dismiss("nope")
    desk.words.remove("nope")
    assert desk.saves == 0
