"""Tests for the About page: support addresses, share links, and the page itself.

The address checks recompute every checksum from scratch, because one wrong character in a
donation address means someone's money is gone for good.
"""

from __future__ import annotations

import hashlib
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import pytest
from PySide6.QtWidgets import QApplication, QLabel, QPushButton

from whisper_lm import about
from whisper_lm.config import AppConfig
from whisper_lm.ui import FlowHubWindow

_B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
_B58_XRP = "rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz"
_DOCS = Path(__file__).resolve().parents[1] / "docs"


def _b58decode(text: str, alphabet: str = _B58) -> bytes:
    num = 0
    for ch in text:
        num = num * 58 + alphabet.index(ch)
    body = num.to_bytes((num.bit_length() + 7) // 8, "big")
    return b"\0" * (len(text) - len(text.lstrip(alphabet[0]))) + body


def _b58check_version(text: str, alphabet: str = _B58) -> int:
    raw = _b58decode(text, alphabet)
    digest = hashlib.sha256(hashlib.sha256(raw[:-4]).digest()).digest()
    assert digest[:4] == raw[-4:], f"bad checksum: {text}"
    assert len(raw) == 25
    return raw[0]


def _bech32_ok(addr: str) -> bool:
    charset = "qpzry9x8gf2tvdw0s3jn54khce6mua7l"
    hrp, data = addr.rsplit("1", 1)
    values = [ord(c) >> 5 for c in hrp] + [0] + [ord(c) & 31 for c in hrp] + [charset.index(c) for c in data]
    chk = 1
    for v in values:
        top = chk >> 25
        chk = (chk & 0x1FFFFFF) << 5 ^ v
        for i, gen in enumerate((0x3B6A57B2, 0x26508E6D, 0x1EA119FA, 0x3D4233DD, 0x2A1462B3)):
            chk ^= gen if (top >> i) & 1 else 0
    return hrp == "bc" and chk == 1


def _keccak256(msg: bytes) -> bytes:
    mask = (1 << 64) - 1

    def rol(x: int, n: int) -> int:
        return ((x << n) | (x >> (64 - n))) & mask if n else x

    constants, lfsr = [], 1
    for _ in range(24):
        c = 0
        for j in range(7):
            if lfsr & 1:
                c ^= 1 << ((1 << j) - 1)
            lfsr = (lfsr << 1) ^ (0x171 if lfsr & 0x80 else 0)
        constants.append(c)

    state = [[0] * 5 for _ in range(5)]
    rate = 136
    buf = bytearray(msg) + b"\x01"
    buf += b"\0" * (-len(buf) % rate)
    buf[-1] |= 0x80
    for off in range(0, len(buf), rate):
        for i in range(rate // 8):
            state[i % 5][i // 5] ^= int.from_bytes(buf[off + i * 8 : off + i * 8 + 8], "little")
        for rc in constants:
            col = [state[x][0] ^ state[x][1] ^ state[x][2] ^ state[x][3] ^ state[x][4] for x in range(5)]
            mix = [col[(x - 1) % 5] ^ rol(col[(x + 1) % 5], 1) for x in range(5)]
            for x in range(5):
                for y in range(5):
                    state[x][y] ^= mix[x]
            x, y, cur = 1, 0, state[1][0]
            for t in range(24):
                x, y = y, (2 * x + 3 * y) % 5
                cur, state[x][y] = state[x][y], rol(cur, (t + 1) * (t + 2) // 2 % 64)
            for y in range(5):
                row = [state[x][y] for x in range(5)]
                for x in range(5):
                    state[x][y] = row[x] ^ ((~row[(x + 1) % 5]) & row[(x + 2) % 5] & mask)
            state[0][0] ^= rc
    return b"".join(state[i % 5][i // 5].to_bytes(8, "little") for i in range(4))


def _eip55_ok(addr: str) -> bool:
    body = addr[2:].lower()
    digest = _keccak256(body.encode()).hex()
    want = "".join(c.upper() if c.isalpha() and int(digest[i], 16) >= 8 else c for i, c in enumerate(body))
    return addr.startswith("0x") and len(body) == 40 and addr[2:] == want


def test_keccak_helper_is_correct() -> None:
    assert _keccak256(b"").hex() == "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"


_CHECKS = {
    "BTC": _bech32_ok,
    "ETH": _eip55_ok,
    "SOL": lambda a: len(_b58decode(a)) == 32,
    "TRX": lambda a: _b58check_version(a) == 0x41,
    "LTC": lambda a: _b58check_version(a) == 0x30,
    "DOGE": lambda a: _b58check_version(a) == 0x1E,
    "XRP": lambda a: len(_b58decode(a, _B58_XRP)) <= 25 and _xrp_ok(a),
}


def _xrp_ok(addr: str) -> bool:
    raw = _b58decode(addr, _B58_XRP)
    return hashlib.sha256(hashlib.sha256(raw[:-4]).digest()).digest()[:4] == raw[-4:] and raw[0] == 0


def test_every_coin_has_a_checksum_test() -> None:
    assert [c.symbol for c in about.SUPPORT_COINS] == list(_CHECKS)
    assert len({c.address for c in about.SUPPORT_COINS}) == len(about.SUPPORT_COINS)


@pytest.mark.parametrize("coin", about.SUPPORT_COINS, ids=lambda c: c.symbol)
def test_support_address_checksum(coin: about.SupportCoin) -> None:
    assert coin.address == coin.address.strip()
    assert _CHECKS[coin.symbol](coin.address), f"{coin.symbol} address fails its checksum"
    assert coin.note, "people need to know which network to send on"


@pytest.mark.parametrize("coin", about.SUPPORT_COINS, ids=lambda c: c.symbol)
def test_website_shows_the_same_address(coin: about.SupportCoin) -> None:
    page = (_DOCS / "index.html").read_text(encoding="utf-8")
    assert f'data-address="{coin.address}"' in page
    assert f'<code class="coin-address">{coin.address}</code>' in page
    svg = (_DOCS / "qr" / f"{coin.symbol.lower()}.svg").read_text(encoding="utf-8")
    assert svg == about.qr_svg(coin.address), "run scripts/build_support_page.py"


def test_share_links_point_at_the_website() -> None:
    assert {t.key for t in about.SHARE_TARGETS} == {"whatsapp", "telegram", "x", "linkedin"}
    for target in about.SHARE_TARGETS:
        url = urlparse(target.url)
        assert url.scheme == "https"
        assert any(about.WEBSITE_URL in v for vals in parse_qs(url.query).values() for v in vals), target.key


def _hub(copied: list[str] | None = None) -> FlowHubWindow:
    QApplication.instance() or QApplication([])
    sink = copied if copied is not None else []
    return FlowHubWindow(AppConfig(), on_save_config=lambda _c: None, on_copy_text=sink.append)


def test_about_is_the_last_page_and_opens_by_name() -> None:
    hub = _hub()
    assert [b.text().strip() for b in hub._nav_buttons][-1] == "About"
    hub._switch_page(4)
    assert hub._stack.currentIndex() == 4
    text = " ".join(lbl.text() for lbl in hub._stack.currentWidget().findChildren(QLabel))
    assert about.APP_SUMMARY in text
    assert "Who makes it" not in text
    assert "Buy me a coffee" in text
    hub.close()


def test_picking_a_coin_shows_and_copies_exactly_that_address() -> None:
    copied: list[str] = []
    hub = _hub(copied)
    for coin in about.SUPPORT_COINS:
        hub._support_coin_btns[coin.symbol].click()
        assert hub._support_address_lbl.text() == coin.address
        assert hub._support_qr.payload == coin.address
        assert coin.note in hub._support_note_lbl.text()
        active = [s for s, b in hub._support_coin_btns.items() if b.property("active") == "true"]
        assert active == [coin.symbol]
        hub._support_copy_btn.click()
        assert copied[-1] == coin.address
    hub.close()


def test_share_buttons_open_the_right_links(monkeypatch) -> None:
    opened: list[str] = []
    monkeypatch.setattr("whisper_lm.ui.QDesktopServices.openUrl", lambda u: opened.append(u.toString()) or True)
    copied: list[str] = []
    hub = _hub(copied)
    buttons = {b.text(): b for b in hub._stack.widget(4).findChildren(QPushButton)}
    buttons["Copy link"].click()
    assert copied == [about.WEBSITE_URL]
    for target in about.SHARE_TARGETS:
        buttons[target.label].click()
    assert len(opened) == len(about.SHARE_TARGETS)
    hub.close()


def test_copy_button_is_actually_visible() -> None:
    """A page-wide "background: transparent" once blanked this button out (dark text on dark)."""
    hub = _hub()
    hub._switch_page(4)
    btn = hub._support_copy_btn
    btn.resize(btn.sizeHint())
    image = btn.grab().toImage()
    assert image.pixelColor(image.width() // 2, 4).lightness() > 200
    hub.close()
