"""The list model must reach the right rows using edits, never a rebuild, or the page jumps."""

from __future__ import annotations

import random

from PySide6.QtCore import QModelIndex
from PySide6.QtWidgets import QApplication

from whisper_lm.hub.models import RowsModel


def _rows(*keys: str) -> list[dict]:
    return [{"key": k, "text": k.upper()} for k in keys]


def _watched(model: RowsModel) -> list[tuple]:
    QApplication.instance() or QApplication([])
    seen: list[tuple] = []
    model.modelReset.connect(lambda: seen.append(("reset",)))
    model.rowsInserted.connect(lambda _p, a, b: seen.append(("insert", a, b)))
    model.rowsRemoved.connect(lambda _p, a, b: seen.append(("remove", a, b)))
    model.rowsMoved.connect(lambda _p, a, b, _d, to: seen.append(("move", a, to)))
    model.dataChanged.connect(lambda a, _b, *_r: seen.append(("change", a.row())))
    return seen


def test_adding_on_top_is_one_insert() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a", "b", "c"))
    seen = _watched(model)
    model.set_rows(_rows("new", "a", "b", "c"))
    assert seen == [("insert", 0, 0)]


def test_removing_replacing_and_backfilling() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a", "b", "c", "d"))
    seen = _watched(model)
    model.set_rows(_rows("a", "c", "d", "e"))
    assert seen == [("remove", 1, 1), ("insert", 3, 3)]
    assert model.keys == ["a", "c", "d", "e"]


def test_changed_text_updates_the_row_in_place() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a", "b"))
    seen = _watched(model)
    model.set_rows([{"key": "a", "text": "A"}, {"key": "b", "text": "longer"}])
    assert seen == [("change", 1)]
    assert model.get(1)["text"] == "longer"


def test_same_rows_change_nothing() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a", "b"))
    seen = _watched(model)
    counts: list[int] = []
    model.countChanged.connect(lambda: counts.append(model.count))
    model.set_rows(_rows("a", "b"))
    assert seen == [] and counts == []


def test_random_edits_always_end_up_right_without_a_reset() -> None:
    rng = random.Random(4)
    model = RowsModel(("key", "text"))
    pool = [f"k{i}" for i in range(30)]
    current = rng.sample(pool, 12)
    model.set_rows(_rows(*current))
    seen = _watched(model)
    for _ in range(400):
        target = rng.sample(pool, rng.randint(1, 25))
        if set(target).isdisjoint(current):
            continue
        model.set_rows(_rows(*target))
        assert model.keys == target
        assert model.rowCount() == model.count == len(target)
        current = target
    assert ("reset",) not in seen


def test_duplicate_keys_do_not_break_the_list() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a", "b"))
    model.set_rows(_rows("a", "a", "b"))
    assert model.keys == ["a", "a", "b"]


def test_roles_and_bounds() -> None:
    model = RowsModel(("key", "text"))
    model.set_rows(_rows("a"))
    names = {bytes(name.data()).decode(): role for role, name in model.roleNames().items()}
    assert model.data(model.index(0), names["text"]) == "A"
    assert model.data(model.index(5), names["text"]) is None
    assert model.get(9) == {} and model.indexOf("nope") == -1 and model.indexOf("a") == 0
    assert model.rowCount(model.index(0)) == 0 and model.rowCount(QModelIndex()) == 1
