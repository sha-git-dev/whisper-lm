"""The app's designs: colour, type, shape, motion and layout, shared by the window, floating bar and menus.

Everything visual reads from here, so the main window (QML), the painted floating bars and the native
menus always match, and ``tests/test_themes.py`` can check that text stays readable in every design.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

DEFAULT_THEME = "midnight"


@dataclass(frozen=True)
class PillLook:
    """How the always-on-top bars are painted."""

    fill: str
    hover: str
    ink: str  # bars, icons and the spinner
    text: str
    quiet: str  # the lighter half of the tooltip
    line: str
    idle_line: str
    record: str
    stroke: float = 1.2
    radius: float = -1.0  # -1 is a full capsule
    hard_shadow: float = 0.0  # solid offset shadow, drawn in `line`


@dataclass(frozen=True)
class Theme:
    """One complete design. Colours are #RRGGBB or #AARRGGBB, the two forms Qt and QML both read."""

    id: str
    name: str
    blurb: str
    dark: bool

    # Structure
    nav: str  # "sidebar" | "dock" | "tabs" | "masthead"
    square_window: bool
    translucent: bool  # lets a blurred desktop show through where Windows supports it

    # Colour
    ground: str
    ground_alt: str
    surface: str
    raised: str
    hover: str
    line: str
    control_line: str
    text: str
    muted: str
    accent: str
    on_accent: str
    accent_text: str
    accent_soft: str
    primary: str
    on_primary: str
    good: str
    bad: str
    bad_soft: str
    scrim: str
    shadow: str
    tints: tuple[str, ...]  # fills for word cards; `text` is readable on all of them

    # Type
    ui_font: str
    display_font: str
    reading_font: str
    fonts: tuple[str, ...]
    title_px: int
    title_weight: int
    title_tracking: float
    section_px: int
    section_weight: int
    body_px: int
    body_weight: int
    reading_px: int
    reading_leading: float
    meta_px: int

    # Shape
    sheet_radius: float
    card_radius: float
    control_radius: float
    chip_radius: float
    stroke: float
    shadow_style: str  # "none" | "soft" | "hard"

    # Motion
    fast_ms: int
    base_ms: int
    slow_ms: int
    curve: tuple[float, float, float, float]
    bounce: float  # 0 = settles without overshoot

    pill: PillLook

    def as_map(self) -> dict[str, Any]:
        """The theme as plain values for QML, in the names the ``T`` singleton reads."""
        out: dict[str, Any] = {}
        for key, value in self.__dict__.items():
            if key == "pill":
                continue
            head, *rest = key.split("_")
            out[head + "".join(part.title() for part in rest)] = list(value) if isinstance(value, tuple) else value
        return out

    def menu_qss(self) -> str:
        """Style for the native menus (tray, floating bar, record picker)."""
        radius = min(10, int(self.card_radius))
        item_radius = min(7, int(self.control_radius))
        width = 2 if self.stroke > 1.5 else 1
        fill, line = opaque(self.raised, self.ground), opaque(self.control_line, self.ground)
        return (
            f"QMenu {{ background-color: {fill}; color: {self.text}; border: {width}px solid {line};"
            f" padding: 6px; border-radius: {radius}px; font-family: 'Segoe UI'; font-size: 13px; }}"
            f"QMenu::item {{ padding: 7px 26px 7px 14px; border-radius: {item_radius}px; background: transparent; }}"
            f"QMenu::item:selected {{ background-color: {self.accent}; color: {self.on_accent}; }}"
            f"QMenu::item:disabled {{ color: {self.muted}; background: transparent; }}"
            f"QMenu::separator {{ height: 1px; margin: 5px 8px; background: {line}; }}"
        )


_MIDNIGHT = Theme(
    id="midnight",
    name="Midnight",
    blurb="Dark and quiet. Everything snaps into place.",
    dark=True,
    nav="sidebar",
    square_window=False,
    translucent=False,
    ground="#0A0A0D",
    ground_alt="#0A0A0D",
    surface="#131318",
    raised="#1C1C23",
    hover="#25252E",
    line="#26262F",
    control_line="#34343F",
    text="#F3F3F7",
    muted="#A3A3B1",
    accent="#7B8BFF",
    on_accent="#0B0C16",
    accent_text="#9AA6FF",
    accent_soft="#21233A",
    primary="#F3F3F7",
    on_primary="#0B0B0F",
    good="#4ADE9C",
    bad="#FF8A8A",
    bad_soft="#381C21",
    scrim="#B3000000",
    shadow="#80000000",
    tints=("#1C1C23",),
    ui_font="Geist",
    display_font="Geist",
    reading_font="Geist",
    fonts=("Geist-Regular", "Geist-Medium", "Geist-SemiBold"),
    title_px=25,
    title_weight=600,
    title_tracking=-0.6,
    section_px=15,
    section_weight=600,
    body_px=14,
    body_weight=400,
    reading_px=15,
    reading_leading=1.5,
    meta_px=13,
    sheet_radius=14,
    card_radius=12,
    control_radius=8,
    chip_radius=8,
    stroke=1,
    shadow_style="none",
    fast_ms=120,
    base_ms=180,
    slow_ms=420,
    curve=(0.23, 1.0, 0.32, 1.0),
    bounce=0.0,
    pill=PillLook(
        fill="#F0000000",
        hover="#F53A3A3E",
        ink="#FFFFFF",
        text="#F5F5F7",
        quiet="#CDCDD2",
        line="#5CFFFFFF",
        idle_line="#8FFFFFFF",
        record="#EF4444",
    ),
)

_GLASS = Theme(
    id="glass",
    name="Glass",
    blurb="Light, soft and see-through, with a dock at the bottom.",
    dark=False,
    nav="dock",
    square_window=False,
    translucent=True,
    ground="#E6EDFA",
    ground_alt="#FBE9DF",
    surface="#B8FFFFFF",
    raised="#E6FFFFFF",
    hover="#F2FFFFFF",
    line="#24365F99",
    control_line="#38365F99",
    text="#0C1426",
    muted="#465372",
    accent="#0B63F6",
    on_accent="#FFFFFF",
    accent_text="#0A50CC",
    accent_soft="#1F0B63F6",
    primary="#0B63F6",
    on_primary="#FFFFFF",
    good="#0B6B43",
    bad="#B3172B",
    bad_soft="#1FB3172B",
    scrim="#66152544",
    shadow="#2E1B3A72",
    tints=("#E6FFFFFF",),
    ui_font="Figtree",
    display_font="Figtree",
    reading_font="Figtree",
    fonts=("Figtree-Regular", "Figtree-Medium", "Figtree-SemiBold", "Figtree-Bold"),
    title_px=33,
    title_weight=700,
    title_tracking=-0.9,
    section_px=18,
    section_weight=600,
    body_px=15,
    body_weight=500,
    reading_px=15,
    reading_leading=1.5,
    meta_px=13,
    sheet_radius=26,
    card_radius=20,
    control_radius=17,
    chip_radius=17,
    stroke=1,
    shadow_style="soft",
    fast_ms=160,
    base_ms=260,
    slow_ms=560,
    curve=(0.32, 0.72, 0.0, 1.0),
    bounce=0.18,
    pill=PillLook(
        fill="#F2F7FAFF",
        hover="#FFD9E6FF",
        ink="#12305F",
        text="#0C1426",
        quiet="#465372",
        line="#4D365F99",
        idle_line="#99365F99",
        record="#D6213A",
    ),
)

_COMIC = Theme(
    id="comic",
    name="Comic",
    blurb="Loud ink, stickers and speech bubbles.",
    dark=False,
    nav="tabs",
    square_window=False,
    translucent=False,
    ground="#FFD02E",
    ground_alt="#FFBE0B",
    surface="#FFFFFF",
    raised="#FFF4CC",
    hover="#FFE88A",
    line="#1B1503",
    control_line="#1B1503",
    text="#1B1503",
    muted="#5A4E26",
    accent="#FF5A3C",
    on_accent="#1B1503",
    accent_text="#B32A10",
    accent_soft="#FFD9CF",
    primary="#FF5A3C",
    on_primary="#1B1503",
    good="#0A6B3B",
    bad="#B3200E",
    bad_soft="#FFD9CF",
    scrim="#8C1B1503",
    shadow="#1B1503",
    tints=("#FFE88A", "#B9EBFF", "#C6F3D2", "#FFD0C6", "#E3D7FF"),
    ui_font="Baloo Bhaijaan 2",
    display_font="Baloo Bhaijaan 2",
    reading_font="Baloo Bhaijaan 2",
    fonts=("BalooBhaijaan2-Medium", "BalooBhaijaan2-SemiBold", "BalooBhaijaan2-Bold", "BalooBhaijaan2-ExtraBold"),
    title_px=42,
    title_weight=800,
    title_tracking=-0.8,
    section_px=23,
    section_weight=700,
    body_px=16,
    body_weight=500,
    reading_px=16,
    reading_leading=1.12,
    meta_px=14,
    sheet_radius=20,
    card_radius=16,
    control_radius=12,
    chip_radius=11,
    stroke=2.5,
    shadow_style="hard",
    fast_ms=110,
    base_ms=240,
    slow_ms=680,
    curve=(0.22, 1.0, 0.36, 1.0),
    bounce=0.55,
    pill=PillLook(
        fill="#FFD02E",
        hover="#FF5A3C",
        ink="#1B1503",
        text="#1B1503",
        quiet="#1B1503",
        line="#1B1503",
        idle_line="#1B1503",
        record="#D92B0F",
        stroke=2.0,
        hard_shadow=2.5,
    ),
)

_PAPER = Theme(
    id="paper",
    name="Paper",
    blurb="Black ink on white, set like a good newspaper.",
    dark=False,
    nav="masthead",
    square_window=True,
    translucent=False,
    ground="#FCFCFB",
    ground_alt="#FCFCFB",
    surface="#FCFCFB",
    raised="#F3F3F1",
    hover="#EDEDEA",
    line="#D8D8D4",
    control_line="#8F8F8A",
    text="#141414",
    muted="#5B5B57",
    accent="#C8201A",
    on_accent="#FFFFFF",
    accent_text="#B71B16",
    accent_soft="#F8E4E2",
    primary="#141414",
    on_primary="#FCFCFB",
    good="#1F6B3A",
    bad="#B71B16",
    bad_soft="#F8E4E2",
    scrim="#73141414",
    shadow="#26000000",
    tints=("#FCFCFB",),
    ui_font="Geist",
    display_font="Newsreader Display",
    reading_font="Newsreader Text",
    fonts=(
        "Geist-Regular",
        "Geist-Medium",
        "Geist-SemiBold",
        "NewsreaderDisplay-Regular",
        "NewsreaderDisplay-Medium",
        "NewsreaderText-Regular",
        "NewsreaderText-Medium",
        "NewsreaderText-SemiBold",
    ),
    title_px=50,
    title_weight=500,
    title_tracking=-1.2,
    section_px=25,
    section_weight=500,
    body_px=14,
    body_weight=400,
    reading_px=18,
    reading_leading=1.36,
    meta_px=13,
    sheet_radius=0,
    card_radius=0,
    control_radius=0,
    chip_radius=0,
    stroke=1,
    shadow_style="none",
    fast_ms=90,
    base_ms=140,
    slow_ms=380,
    curve=(0.25, 0.1, 0.25, 1.0),
    bounce=0.0,
    pill=PillLook(
        fill="#FCFCFB",
        hover="#E6E6E2",
        ink="#141414",
        text="#141414",
        quiet="#5B5B57",
        line="#141414",
        idle_line="#141414",
        record="#C8201A",
        stroke=1.2,
        radius=2.0,
    ),
)

THEMES: dict[str, Theme] = {theme.id: theme for theme in (_MIDNIGHT, _GLASS, _COMIC, _PAPER)}


def get_theme(theme_id: str) -> Theme:
    """The chosen design, or the default when the saved name is unknown."""
    return THEMES.get(theme_id, THEMES[DEFAULT_THEME])


# --- colour maths, shared by the tests and the menus -------------------------------------------------


def parse_color(value: str) -> tuple[int, int, int, float]:
    """``#RRGGBB`` or ``#AARRGGBB`` to (red, green, blue, opacity from 0 to 1)."""
    raw = value.lstrip("#")
    alpha = int(raw[:2], 16) / 255.0 if len(raw) == 8 else 1.0
    body = raw[-6:]
    return int(body[0:2], 16), int(body[2:4], 16), int(body[4:6], 16), alpha


def opaque(value: str, behind: str) -> str:
    """Flatten a see-through colour onto a solid one."""
    red, green, blue, alpha = parse_color(value)
    base = parse_color(behind)
    mixed = (round(c * alpha + b * (1.0 - alpha)) for c, b in zip((red, green, blue), base))
    return "#" + "".join(f"{part:02X}" for part in mixed)


def contrast(first: str, second: str) -> float:
    """WCAG contrast ratio between two solid colours (1 to 21)."""

    def luminance(value: str) -> float:
        parts = [channel / 255.0 for channel in parse_color(value)[:3]]
        linear = [p / 12.92 if p <= 0.04045 else ((p + 0.055) / 1.055) ** 2.4 for p in parts]
        return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]

    light, dark = sorted((luminance(first), luminance(second)), reverse=True)
    return (light + 0.05) / (dark + 0.05)
