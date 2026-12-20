"""What the About page says: the app, how to support it, and how to share it.

The support addresses are public receive addresses. ``tests/test_about.py`` recomputes every
checksum and checks the website shows the same ones, so change them here and nowhere else, then
run ``scripts/build_support_page.py`` to refresh the website.
"""

from __future__ import annotations

from dataclasses import dataclass
import io
from urllib.parse import urlencode

import segno

WEBSITE_URL = "https://sharif-git-dev.github.io/whisper-lm/"
REPO_URL = "https://github.com/sharif-git-dev/whisper-lm"
RELEASES_URL = f"{REPO_URL}/releases"
ISSUES_URL = f"{REPO_URL}/issues/new"

APP_SUMMARY = (
    "Free dictation and meeting notes for Windows. Hold a key, talk, and clean text lands wherever "
    "you're typing, in English or Arabic. Your voice is turned into text on this PC, not on a server."
)
BUILT_WITH = (
    "Built with whisper.cpp, OpenAI Whisper, llama.cpp, Qwen3, Silero VAD, ONNX Runtime and Qt."
)

SUPPORT_TEXT = (
    "WhisperLM is free and there is no paid version. If it saves you time and you'd like to say "
    "thanks, any of these works. It's completely optional, and nothing is locked."
)

SHARE_TEXT = (
    "WhisperLM: hold a key, talk, and clean text appears in any Windows app. Free, runs on your "
    "own PC, English and Arabic."
)


@dataclass(frozen=True)
class SupportCoin:
    """One public receive address and the networks it can be used on."""

    symbol: str
    name: str
    address: str
    note: str


# Networks listed here are the ones the receiving wallet actually shows balances for.
SUPPORT_COINS: tuple[SupportCoin, ...] = (
    SupportCoin(
        "BTC",
        "Bitcoin",
        "bc1qq0lvs3ex4zzg8tyenzejee6navz4datcd59xpg",
        "BTC on the Bitcoin network.",
    ),
    SupportCoin(
        "ETH",
        "Ethereum",
        "0x17480285997904970F1E9a041DEDd0176E56587C",
        "ETH on Ethereum, Base or Optimism. USDT or USDC on Ethereum, BNB Chain or Polygon.",
    ),
    SupportCoin(
        "SOL",
        "Solana",
        "67q1myucwysH8We3BJMdXTZVoaxef8CNf5xe4q5RVuuQ",
        "SOL, USDC or USDT on the Solana network.",
    ),
    SupportCoin(
        "TRX",
        "Tron",
        "TLJyEdtM6L5PPm6kupNrk7h2LzHugZbWAA",
        "USDT (TRC-20) or TRX on the Tron network.",
    ),
    SupportCoin(
        "LTC",
        "Litecoin",
        "LW1qKQCfDUrWmZfW2qjVpd6xCNLC9toe7u",
        "LTC on the Litecoin network.",
    ),
    SupportCoin(
        "DOGE",
        "Dogecoin",
        "DHysenCoZiSMwUtuFsGQULxJ9VLjxf6G2k",
        "DOGE on the Dogecoin network.",
    ),
    SupportCoin(
        "XRP",
        "XRP",
        "rqqxvvYKpdCAXyoU2GeMcpDXwhZxAyWhN",
        "XRP Ledger, no destination tag needed. The first payment has to be at least 1 XRP.",
    ),
)


@dataclass(frozen=True)
class ShareTarget:
    """A place to share the website link from the About page."""

    key: str
    label: str
    url: str


SHARE_TARGETS: tuple[ShareTarget, ...] = (
    ShareTarget("whatsapp", "WhatsApp", f"https://wa.me/?{urlencode({'text': f'{SHARE_TEXT} {WEBSITE_URL}'})}"),
    ShareTarget("telegram", "Telegram", f"https://t.me/share/url?{urlencode({'url': WEBSITE_URL, 'text': SHARE_TEXT})}"),
    ShareTarget("x", "X", f"https://x.com/intent/post?{urlencode({'text': SHARE_TEXT, 'url': WEBSITE_URL})}"),
    ShareTarget("linkedin", "LinkedIn", f"https://www.linkedin.com/sharing/share-offsite/?{urlencode({'url': WEBSITE_URL})}"),
)


def qr_matrix(payload: str) -> list[list[bool]]:
    """Return the QR modules for *payload* (True = dark), without the quiet zone."""
    return [[bool(cell) for cell in row] for row in segno.make_qr(payload, error="m").matrix]


def qr_svg(payload: str) -> str:
    """Return a standalone SVG of the same QR code for the website (quiet zone included)."""
    out = io.BytesIO()
    segno.make_qr(payload, error="m").save(
        out, kind="svg", border=3, dark="#0b0b0f", light="#ffffff", xmldecl=False, svgclass=None, lineclass=None, omitsize=True
    )
    return out.getvalue().decode("utf-8").strip() + "\n"
