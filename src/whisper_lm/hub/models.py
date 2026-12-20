"""List model for QML that applies the smallest possible edits, so lists animate instead of jumping."""

from __future__ import annotations

from typing import Any, Iterable

from PySide6.QtCore import (
    Property,
    QAbstractListModel,
    QByteArray,
    QModelIndex,
    QObject,
    QPersistentModelIndex,
    Qt,
    Signal,
    Slot,
)

Row = dict[str, Any]


class RowsModel(QAbstractListModel):
    """Rows are plain dicts with the same fields; ``key`` identifies a row across updates.

    ``set_rows`` works out which rows were removed, added, moved or changed. Rebuilding the list instead
    would throw away the scroll position and replay every row's entrance.
    """

    countChanged = Signal()

    def __init__(self, fields: Iterable[str], key: str = "key", parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._fields = tuple(fields)
        self._key = key
        assert key in self._fields
        self._rows: list[Row] = []
        first = int(Qt.ItemDataRole.UserRole) + 1
        self._roles = {first + i: name for i, name in enumerate(self._fields)}

    # --- Qt model interface ---

    def rowCount(self, parent: QModelIndex | QPersistentModelIndex = QModelIndex()) -> int:
        return 0 if parent.isValid() else len(self._rows)

    def data(self, index: QModelIndex | QPersistentModelIndex, role: int = 0) -> Any:
        name = self._roles.get(role)
        row = index.row()
        if name is None or not 0 <= row < len(self._rows):
            return None
        return self._rows[row].get(name)

    def roleNames(self) -> dict[int, QByteArray]:
        return {role: QByteArray(name.encode()) for role, name in self._roles.items()}

    # --- for QML and the controllers ---

    @Property(int, notify=countChanged)
    def count(self) -> int:
        return len(self._rows)

    @Slot(int, result="QVariantMap")
    def get(self, row: int) -> Row:
        return dict(self._rows[row]) if 0 <= row < len(self._rows) else {}

    @Slot(str, result=int)
    def indexOf(self, key: str) -> int:
        return next((i for i, row in enumerate(self._rows) if row[self._key] == key), -1)

    @property
    def rows(self) -> list[Row]:
        return list(self._rows)

    @property
    def keys(self) -> list[Any]:
        return [row[self._key] for row in self._rows]

    def set_rows(self, rows: Iterable[Row]) -> None:
        """Turn the current rows into *rows* with removals, inserts, moves and updates."""
        new = list(rows)
        key = self._key
        new_keys = [row[key] for row in new]
        wanted = set(new_keys)
        before = len(self._rows)
        if len(wanted) != len(new) or not self._rows or wanted.isdisjoint(self.keys):
            if self._rows != new:
                self.beginResetModel()
                self._rows = new
                self.endResetModel()
        else:
            self._drop_missing(wanted)
            self._place(new)
        if len(self._rows) != before:
            self.countChanged.emit()

    def _drop_missing(self, wanted: set[Any]) -> None:
        key = self._key
        last = len(self._rows) - 1
        while last >= 0:
            if self._rows[last][key] in wanted:
                last -= 1
                continue
            first = last
            while first > 0 and self._rows[first - 1][key] not in wanted:
                first -= 1
            self.beginRemoveRows(QModelIndex(), first, last)
            del self._rows[first : last + 1]
            self.endRemoveRows()
            last = first - 1

    def _place(self, new: list[Row]) -> None:
        key = self._key
        have = set(self.keys)
        at = 0
        while at < len(new):
            row = new[at]
            if row[key] not in have:
                stop = at + 1
                while stop < len(new) and new[stop][key] not in have:
                    stop += 1
                self.beginInsertRows(QModelIndex(), at, stop - 1)
                self._rows[at:at] = new[at:stop]
                self.endInsertRows()
                at = stop
                continue
            if self._rows[at][key] != row[key]:
                source = next(i for i in range(at + 1, len(self._rows)) if self._rows[i][key] == row[key])
                self.beginMoveRows(QModelIndex(), source, source, QModelIndex(), at)
                self._rows.insert(at, self._rows.pop(source))
                self.endMoveRows()
            if self._rows[at] != row:
                self._rows[at] = row
                spot = self.index(at)
                self.dataChanged.emit(spot, spot)
            at += 1
