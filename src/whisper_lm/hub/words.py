"""Dictionary page: your words, and the ones WhisperLM suggests from what you say."""

from __future__ import annotations

import re
from typing import Any, Callable

from PySide6.QtCore import Property, QObject, QTimer, Signal, Slot

from whisper_lm.config import AppConfig
from whisper_lm.hub.models import RowsModel
from whisper_lm.hub.wording import display_text

MAX_TERM_LENGTH = 60
_LEARN_TIMEOUT_MS = 20_000


def _key(term: str) -> str:
    return term.strip().lower()


def _without(terms: list[str], term: str) -> list[str]:
    return [t for t in terms if _key(t) != _key(term)]


class WordsController(QObject):
    """Every change is saved at once. The models are then edited row by row, so the page never jumps.

    New words go to the front of the list, both because that is where they are shown and because only
    the first terms of the dictionary fit into Whisper's prompt.
    """

    changed = Signal()
    learningChanged = Signal()
    undoable = Signal(str)  # a message for the toast that offers Undo

    def __init__(
        self,
        get_config: Callable[[], AppConfig],
        save: Callable[..., None],
        on_relearn: Callable[[], None],
        parent: QObject | None = None,
    ) -> None:
        super().__init__(parent)
        self._config = get_config
        self._save = save
        self._on_relearn = on_relearn
        self._undo: Callable[[], None] | None = None
        self._learning = False
        self._order: list[str] = []
        self._words = RowsModel(("key", "term"), parent=self)
        self._suggestions = RowsModel(("key", "term"), parent=self)
        self._learn_timer = QTimer(self)
        self._learn_timer.setSingleShot(True)
        self._learn_timer.setInterval(_LEARN_TIMEOUT_MS)
        self._learn_timer.timeout.connect(lambda: self._set_learning(False))

    # --- keeping the lists in step with the settings ---

    def sync(self) -> None:
        cfg = self._config()
        words: dict[str, str] = {}
        for term in cfg.custom_dictionary:
            if _key(term):
                words.setdefault(_key(term), term.strip())
        self._words.set_rows({"key": key, "term": display_text(term)} for key, term in words.items())

        hidden = set(words) | {_key(term) for term in cfg.auto_dictionary_dismissed}
        offered: dict[str, str] = {}
        if cfg.auto_dictionary_enabled:
            for term in cfg.auto_dictionary:
                if _key(term) and _key(term) not in hidden:
                    offered.setdefault(_key(term), term.strip())
        # Learning again ranks the terms afresh. What is already on screen stays put and news goes last.
        self._order = [key for key in self._order if key in offered]
        self._order += [key for key in offered if key not in self._order]
        self._suggestions.set_rows({"key": key, "term": display_text(offered[key])} for key in self._order)
        self.changed.emit()

    def learned(self, terms: list[str]) -> None:
        """The background learner finished."""
        self._config().auto_dictionary = [str(term) for term in terms]
        self._set_learning(False)
        self.sync()

    # --- what the page shows ---

    @Property(QObject, constant=True)
    def words(self) -> RowsModel:
        return self._words

    @Property(QObject, constant=True)
    def suggestions(self) -> RowsModel:
        return self._suggestions

    @Property(bool, notify=changed)
    def enabled(self) -> bool:
        return self._config().auto_dictionary_enabled

    @Property(bool, notify=learningChanged)
    def learning(self) -> bool:
        return self._learning

    def _set_learning(self, active: bool) -> None:
        if active:
            self._learn_timer.start()
        else:
            self._learn_timer.stop()
        if active != self._learning:
            self._learning = active
            self.learningChanged.emit()

    # --- what the page does ---

    @Slot(str, result="QVariantMap")
    def add(self, text: str) -> dict[str, Any]:
        """Add what was typed. Commas or new lines separate several words.

        Returns ``{"result": "added" | "exists" | "empty", "key": <the word now on top>}``.
        """
        terms = [re.sub(r"\s+", " ", part).strip()[:MAX_TERM_LENGTH] for part in re.split(r"[,\n\u060c]", text)]
        terms = [term for term in terms if term]
        if not terms:
            return {"result": "empty", "key": ""}
        current = list(self._config().custom_dictionary)
        fresh = [term for term in dict.fromkeys(terms) if term not in current]
        if not fresh:
            return {"result": "exists", "key": _key(terms[0])}
        for term in reversed(fresh):
            current = [term, *_without(current, term)]  # a new spelling replaces the old one
        self._undo = None
        self._save(custom_dictionary=current)
        self.sync()
        return {"result": "added", "key": _key(fresh[0])}

    @Slot(str)
    def accept(self, key: str) -> None:
        """Yes: the suggestion becomes one of your words, at the top."""
        term = self._find(self._config().auto_dictionary, key)
        if term is not None:
            self.add(term)

    @Slot(str)
    def dismiss(self, key: str) -> None:
        """No: never suggest this again."""
        cfg = self._config()
        term = self._find(cfg.auto_dictionary, key)
        if term is None:
            return
        place = self._order.index(key) if key in self._order else len(self._order)
        learned = list(cfg.auto_dictionary)

        def undo() -> None:
            now = self._config()
            terms = now.auto_dictionary if self._find(now.auto_dictionary, key) else [*now.auto_dictionary, term]
            self._order.insert(min(place, len(self._order)), key)
            self._save(auto_dictionary=list(terms), auto_dictionary_dismissed=_without(now.auto_dictionary_dismissed, term))
            self.sync()

        self._undo = undo
        self._save(
            auto_dictionary=_without(learned, term),
            auto_dictionary_dismissed=[*_without(cfg.auto_dictionary_dismissed, term), term],
        )
        self.sync()
        self.undoable.emit(f"Won't suggest {term} again")

    @Slot(str)
    def remove(self, key: str) -> None:
        """Take a word out of your list."""
        current = list(self._config().custom_dictionary)
        term = self._find(current, key)
        if term is None:
            return
        place = current.index(term)

        def undo() -> None:
            terms = _without(self._config().custom_dictionary, term)
            terms.insert(min(place, len(terms)), term)
            self._save(custom_dictionary=terms)
            self.sync()

        self._undo = undo
        self._save(custom_dictionary=_without(current, term))
        self.sync()
        self.undoable.emit(f"Removed {term}")

    @Slot()
    def undo(self) -> None:
        action, self._undo = self._undo, None
        if action is not None:
            action()

    @Slot()
    def relearn(self) -> None:
        self._set_learning(True)
        self._on_relearn()

    @Slot(bool)
    def setEnabled(self, enabled: bool) -> None:
        if enabled != self._config().auto_dictionary_enabled:
            self._save(auto_dictionary_enabled=enabled)
            self.sync()

    @staticmethod
    def _find(terms: list[str], key: str) -> str | None:
        return next((term.strip() for term in terms if _key(term) == key), None)
