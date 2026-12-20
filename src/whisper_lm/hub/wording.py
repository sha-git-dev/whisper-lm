"""Turns stored values (file names, timestamps, seconds) into words people read."""

from __future__ import annotations

from datetime import date, datetime
import re

from PySide6.QtCore import QLocale, QTime

_ARABIC_RE = re.compile(r"[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]")
_LATIN_RE = re.compile(r"[A-Za-z]")

# Windows reports programs by file name. These are the ones whose file name is not what people call them.
_APP_NAMES = {
    "code": "VS Code",
    "code - insiders": "VS Code Insiders",
    "excel": "Excel",
    "explorer": "File Explorer",
    "ms-teams": "Teams",
    "msedge": "Edge",
    "msteams": "Teams",
    "olk": "Outlook",
    "onenote": "OneNote",
    "outlook": "Outlook",
    "powerpnt": "PowerPoint",
    "windowsterminal": "Terminal",
    "winword": "Word",
}


def friendly_app(name: str) -> str:
    """'WhatsApp.Root.exe' -> 'WhatsApp', 'chrome.exe' -> 'Chrome'."""
    base = name.strip()
    if base.lower().endswith(".exe"):
        base = base[:-4]
    if base.lower().endswith(".root"):
        base = base[:-5]
    known = _APP_NAMES.get(base.lower())
    if known:
        return known
    return base[:1].upper() + base[1:] if base.islower() else base


def clock(hour: int, minute: int) -> str:
    """Time of day the way this PC shows it: '2:05 PM' or '14:05'."""
    return QLocale.system().toString(QTime(hour, minute), QLocale.FormatType.ShortFormat)


def clock_from(text: str) -> str:
    """'20:53:22' or '20:53' to this PC's style. Anything unreadable comes back unchanged."""
    parts = text.split(":")
    try:
        hour, minute = int(parts[0]), int(parts[1])
    except (IndexError, ValueError):
        return text
    return clock(hour, minute) if 0 <= hour < 24 and 0 <= minute < 60 else text


def friendly_day(day: date, today: date | None = None) -> str:
    """'Today', 'Yesterday', 'Tue 15 Dec', or 'Tue 15 Dec 2025' for another year."""
    ref = today or datetime.now().date()
    gap = (ref - day).days
    if gap == 0:
        return "Today"
    if gap == 1:
        return "Yesterday"
    label = f"{day.strftime('%a')} {day.day} {day.strftime('%b')}"
    return label if day.year == ref.year else f"{label} {day.year}"


def friendly_moment(stamp: str, today: date | None = None) -> str:
    """'2026-12-18 22:27' -> 'Yesterday, 10:27 PM'."""
    try:
        moment = datetime.strptime(stamp.strip()[:16].replace("T", " "), "%Y-%m-%d %H:%M")
    except ValueError:
        return stamp
    return f"{friendly_day(moment.date(), today)}, {clock(moment.hour, moment.minute)}"


def friendly_length(seconds: float) -> str:
    """'7 sec', '7 min', '5 h 11 min'."""
    total = max(0, int(seconds))
    if total < 60:
        return f"{total} sec"
    minutes = round(total / 60)
    if minutes < 60:
        return f"{minutes} min"
    hours, rest = divmod(minutes, 60)
    return f"{hours} h {rest} min" if rest else f"{hours} h"


def friendly_size(size_bytes: int) -> str:
    """'325 MB', '1.2 GB'."""
    if size_bytes >= 1_000_000_000:
        return f"{size_bytes / 1_000_000_000:.1f} GB"
    if size_bytes >= 1_000_000:
        return f"{size_bytes / 1_000_000:.0f} MB"
    return f"{max(1, round(size_bytes / 1000))} KB"


def friendly_hotkey(hotkey: str) -> str:
    """'ctrl+win' -> 'Ctrl + Win'."""
    return " + ".join(part.replace("_", " ").title() for part in hotkey.split("+") if part)


def plural(count: int, one: str, many: str | None = None) -> str:
    """'1 word', '4,766 words'."""
    return f"{count:,} {one if count == 1 else (many or one + 's')}"


def display_text(text: str) -> str:
    """Keep mixed English and Arabic reading left to right when most of it is English."""
    arabic, latin = len(_ARABIC_RE.findall(text)), len(_LATIN_RE.findall(text))
    return f"\u200e{text}" if arabic and latin > arabic else text


def copy_text(text: str) -> str:
    """Undo `display_text` so the invisible direction mark never reaches the clipboard."""
    return text.replace("\u200e", "")
