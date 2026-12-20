"""Pictures the window asks for by name: icons, QR codes and the few shapes a design needs."""

from __future__ import annotations

import math

from PySide6.QtCore import QByteArray, QPointF, QRectF, QSize, Qt
from PySide6.QtGui import QBrush, QColor, QPainter, QPainterPath, QPen, QPixmap, QPolygonF, QRadialGradient
from PySide6.QtQuick import QQuickImageProvider
from PySide6.QtSvg import QSvgRenderer

from whisper_lm import about
from whisper_lm.hub.icons import ICONS

_STROKES = {"play": 0.0, "pause": 0.0}  # drawn solid
_QUIET_ZONE = 4  # blank modules around a QR code; scanners need them


def icon_pixmap(name: str, color: str, side: int, stroke: float = 2.0) -> QPixmap:
    """*name* from `ICONS`, *side* pixels square, in *color* (RRGGBB or AARRGGBB, no '#')."""
    ink = QColor(f"#{color}")
    width = _STROKES.get(name, stroke)
    fill = ink.name() if width == 0.0 else "none"
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="{fill}" stroke="{ink.name()}" '
        f'stroke-width="{width or 1.2}" stroke-linecap="round" stroke-linejoin="round"><path d="{ICONS[name]}"/></svg>'
    )
    pixmap = _blank(side, side)
    painter = _painter(pixmap)
    painter.setOpacity(ink.alphaF())
    QSvgRenderer(QByteArray(svg.encode())).render(painter, QRectF(0, 0, side, side))
    painter.end()
    return pixmap


def qr_pixmap(symbol: str, side: int) -> QPixmap:
    """QR code of a support address. Always black on white, whatever the design, so phones can read it."""
    address = next(coin.address for coin in about.SUPPORT_COINS if coin.symbol == symbol)
    modules = about.qr_matrix(address)
    count = len(modules) + 2 * _QUIET_ZONE
    cell = max(1, side // count)
    pixmap = QPixmap(cell * count, cell * count)
    pixmap.fill(QColor("#FFFFFF"))
    painter = QPainter(pixmap)
    for y, row in enumerate(modules):
        for x, dark in enumerate(row):
            if dark:
                painter.fillRect((x + _QUIET_ZONE) * cell, (y + _QUIET_ZONE) * cell, cell, cell, QColor("#0B0B0F"))
    painter.end()
    return pixmap


def spark_pixmap(color: str, side: int) -> QPixmap:
    """The four-point star from the logo."""
    half, inner = side / 2.0, side * 0.14
    path = QPainterPath(QPointF(half, 0))
    path.quadTo(half + inner, half - inner, side, half)
    path.quadTo(half + inner, half + inner, half, side)
    path.quadTo(half - inner, half + inner, 0, half)
    path.quadTo(half - inner, half - inner, half, 0)
    pixmap = _blank(side, side)
    painter = _painter(pixmap)
    painter.fillPath(path, QColor(f"#{color}"))
    painter.end()
    return pixmap


def burst_pixmap(fill: str, line: str, width: int, height: int, spikes: int = 16) -> QPixmap:
    """A comic-book burst. Spikes vary in length on purpose; an even star reads as a price tag."""
    pixmap = _blank(width, height)
    pen = max(2.0, min(width, height) * 0.02)
    cx, cy = width / 2.0, height / 2.0
    rx, ry = cx - pen * 2.0, cy - pen * 2.0
    points = []
    for i in range(spikes * 2):
        angle = math.pi * i / spikes - math.pi / 2.0
        reach = (0.9 + 0.1 * math.sin(i * 2.3)) if i % 2 == 0 else 0.74
        points.append(QPointF(cx + math.cos(angle) * rx * reach, cy + math.sin(angle) * ry * reach))
    painter = _painter(pixmap)
    painter.setPen(QPen(QColor(f"#{line}"), pen, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
    painter.setBrush(QBrush(QColor(f"#{fill}")))
    painter.drawPolygon(QPolygonF(points))
    painter.end()
    return pixmap


def dots_pixmap(color: str, side: int) -> QPixmap:
    """One tile of halftone printing dots."""
    pixmap = _blank(side, side)
    painter = _painter(pixmap)
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(f"#{color}"))
    radius = side * 0.13
    for x, y in ((0.25, 0.25), (0.75, 0.75)):
        painter.drawEllipse(QPointF(side * x, side * y), radius, radius)
    painter.end()
    return pixmap


def glow_pixmap(base: str, blobs: tuple[str, ...], width: int, height: int) -> QPixmap:
    """A soft field of colour, drawn small and stretched by the caller."""
    pixmap = QPixmap(width, height)
    pixmap.fill(QColor(f"#{base}"))
    painter = QPainter(pixmap)
    spots = ((0.08, 0.02, 0.75), (0.95, 0.12, 0.7), (0.75, 1.0, 0.85), (0.0, 0.95, 0.6))
    for (x, y, reach), color in zip(spots, blobs):
        gradient = QRadialGradient(QPointF(width * x, height * y), max(width, height) * reach)
        tint = QColor(f"#{color}")
        gradient.setColorAt(0.0, tint)
        tint.setAlpha(0)
        gradient.setColorAt(1.0, tint)
        painter.fillRect(pixmap.rect(), QBrush(gradient))
    painter.end()
    return pixmap


def _blank(width: int, height: int) -> QPixmap:
    pixmap = QPixmap(max(1, width), max(1, height))
    pixmap.fill(Qt.GlobalColor.transparent)
    return pixmap


def _painter(pixmap: QPixmap) -> QPainter:
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    return painter


class ArtProvider(QQuickImageProvider):
    """``image://art/<kind>/<parts...>``. Pixmap providers run on the main thread, which Python needs."""

    def __init__(self) -> None:
        super().__init__(QQuickImageProvider.ImageType.Pixmap)

    def requestPixmap(self, image_id: str, size: QSize, wanted: QSize) -> QPixmap:
        kind, *parts = image_id.split("/")
        width = wanted.width() if wanted.width() > 0 else 64
        height = wanted.height() if wanted.height() > 0 else width
        try:
            if kind == "icon":
                pixmap = icon_pixmap(parts[0], parts[1], width, float(parts[2]) if len(parts) > 2 else 2.0)
            elif kind == "qr":
                pixmap = qr_pixmap(parts[0], width)
            elif kind == "spark":
                pixmap = spark_pixmap(parts[0], width)
            elif kind == "burst":
                pixmap = burst_pixmap(parts[0], parts[1], width, height)
            elif kind == "dots":
                pixmap = dots_pixmap(parts[0], width)
            else:
                pixmap = glow_pixmap(parts[0], tuple(parts[1:]), width, height)
        except (KeyError, IndexError, StopIteration, ValueError):
            pixmap = _blank(width, height)
        size.setWidth(pixmap.width())
        size.setHeight(pixmap.height())
        return pixmap
