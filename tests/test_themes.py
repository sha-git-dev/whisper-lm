"""Every design has to stay readable and has to be a different design, not a recolour."""

from __future__ import annotations

from pathlib import Path

import pytest

from whisper_lm.themes import DEFAULT_THEME, THEMES, Theme, contrast, get_theme, opaque

_FONT_DIR = Path(__file__).resolve().parents[1] / "src" / "whisper_lm" / "hub" / "fonts"
_THEMES = pytest.mark.parametrize("theme", THEMES.values(), ids=lambda t: t.id)


def _grounds(theme: Theme) -> list[str]:
    """What can sit behind a card. A see-through design has the user's desktop behind it, so test both ends."""
    grounds = [theme.ground, theme.ground_alt]
    if theme.translucent:
        grounds = [opaque(f"#D9{g.lstrip('#')}", desktop) for g in grounds for desktop in ("#000000", "#FFFFFF")]
    return grounds


@_THEMES
def test_text_is_readable_on_every_surface(theme: Theme) -> None:
    for ground in _grounds(theme):
        surface = opaque(theme.surface, ground)
        for name, back in {
            "ground": ground,
            "surface": surface,
            "raised": opaque(theme.raised, surface),
            "hover": opaque(theme.hover, surface),
            **{f"tint {i}": opaque(tint, surface) for i, tint in enumerate(theme.tints)},
        }.items():
            assert contrast(theme.text, back) >= 7.0, f"text on {name}"
            assert contrast(theme.muted, back) >= 4.5, f"muted text on {name}"
        for name in ("accent_text", "good", "bad"):
            assert contrast(getattr(theme, name), surface) >= 4.5, f"{name} on a card"
        assert contrast(theme.accent_text, opaque(theme.accent_soft, surface)) >= 4.5
        assert contrast(theme.bad, opaque(theme.bad_soft, surface)) >= 4.5
        # A focus ring or a switch has to stand out from what is around it.
        assert contrast(theme.accent_text, surface) >= 3.0
    assert contrast(theme.on_accent, theme.accent) >= 4.5
    assert contrast(theme.on_primary, theme.primary) >= 4.5


@_THEMES
def test_floating_bar_and_menus_are_readable(theme: Theme) -> None:
    look = theme.pill
    for desktop in ("#000000", "#FFFFFF"):
        fill, hover = opaque(look.fill, desktop), opaque(look.hover, desktop)
        assert contrast(look.text, fill) >= 4.5
        assert contrast(look.quiet, fill) >= 4.5
        assert contrast(look.ink, fill) >= 4.5
        assert contrast(look.ink, hover) >= 3.0
        assert contrast(look.record, fill) >= 3.0
    menu = opaque(theme.raised, theme.ground)
    assert contrast(theme.text, menu) >= 7.0
    assert contrast(theme.muted, menu) >= 4.5
    qss = theme.menu_qss()
    assert menu in qss and theme.accent in qss


def test_designs_differ_in_more_than_colour() -> None:
    themes = list(THEMES.values())
    assert len(themes) >= 4
    for field in ("nav", "display_font", "card_radius", "title_px", "slow_ms"):
        assert len({getattr(t, field) for t in themes}) >= 3, f"{field} is nearly the same everywhere"
    assert len({t.nav for t in themes}) == len(themes), "every design has its own navigation"


@_THEMES
def test_fonts_ship_with_the_app(theme: Theme) -> None:
    for name in theme.fonts:
        assert (_FONT_DIR / f"{name}.ttf").is_file(), name


def test_values_reach_qml_under_readable_names() -> None:
    values = get_theme("comic").as_map()
    assert values["cardRadius"] == 16 and values["uiFont"] == "Baloo Bhaijaan 2"
    assert values["onAccent"] == "#1B1503" and isinstance(values["tints"], list)
    assert "pill" not in values


def test_unknown_theme_falls_back_to_the_default() -> None:
    assert get_theme("does-not-exist").id == DEFAULT_THEME
    assert get_theme("").id == DEFAULT_THEME
