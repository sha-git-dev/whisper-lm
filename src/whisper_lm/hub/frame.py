"""Windows behaviour for a window that draws its own edges: snapping, resizing, shadow and glass.

The window is told it has a normal frame, so Windows keeps snapping, animating and shadowing it, and the
space the frame would take is then given to the page (``WM_NCCALCSIZE``).
"""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import sys
from typing import Any

from PySide6.QtCore import Property, QAbstractNativeEventFilter, QCoreApplication, QObject, Qt, Signal, Slot
from PySide6.QtGui import QGuiApplication, QWindow

_WM_NCCALCSIZE, _WM_NCHITTEST, _WM_NCACTIVATE = 0x83, 0x84, 0x86
_WM_NCMOUSEMOVE, _WM_NCLBUTTONDOWN, _WM_NCLBUTTONUP, _WM_NCLBUTTONDBLCLK = 0xA0, 0xA1, 0xA2, 0xA3
_WM_NCMOUSELEAVE = 0x2A2
_HTCLIENT, _HTMAXBUTTON = 1, 9
# (left, right, top, bottom) edge touched -> what Windows should resize
_EDGES = {
    (True, False, False, False): 10,
    (False, True, False, False): 11,
    (False, False, True, False): 12,
    (True, False, True, False): 13,
    (False, True, True, False): 14,
    (False, False, False, True): 15,
    (True, False, False, True): 16,
    (False, True, False, True): 17,
}
_EDGE = 6  # how close to the edge, in unscaled pixels, the pointer starts resizing
_GWL_STYLE = -16
_FRAME_STYLE = 0x00C00000 | 0x00040000 | 0x00020000 | 0x00010000 | 0x00080000  # caption, sizing, min, max, menu
_SWP_REFRAME = 0x0037  # keep position, size and order; only recalculate the frame
_DWM_CORNERS, _DWM_BORDER, _DWM_BACKDROP = 33, 34, 38
_CORNERS_SQUARE, _CORNERS_ROUND = 1, 2
_BACKDROP_NONE, _BACKDROP_ACRYLIC = 1, 3
_SM_FRAME_X, _SM_FRAME_Y, _SM_PADDING = 32, 33, 92
_TME_LEAVE_NONCLIENT = 0x2 | 0x10


class _Margins(ctypes.Structure):
    _fields_ = [(name, ctypes.c_int) for name in ("left", "right", "top", "bottom")]


class _TrackMouse(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("flags", wintypes.DWORD), ("hwnd", wintypes.HWND), ("hover", wintypes.DWORD)]


def _load() -> tuple[Any, Any]:
    if sys.platform != "win32":
        return None, None
    user, dwm = ctypes.WinDLL("user32"), ctypes.WinDLL("dwmapi")
    user.GetWindowLongPtrW.restype = ctypes.c_ssize_t
    user.GetWindowLongPtrW.argtypes = [wintypes.HWND, ctypes.c_int]
    user.SetWindowLongPtrW.restype = ctypes.c_ssize_t
    user.SetWindowLongPtrW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_ssize_t]
    user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, *([ctypes.c_int] * 4), wintypes.UINT]
    user.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user.GetSystemMetricsForDpi.argtypes = [ctypes.c_int, wintypes.UINT]
    user.GetDpiForWindow.argtypes = [wintypes.HWND]
    user.IsZoomed.argtypes = [wintypes.HWND]
    user.DefWindowProcW.restype = ctypes.c_ssize_t
    user.DefWindowProcW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    user.TrackMouseEvent.argtypes = [ctypes.POINTER(_TrackMouse)]
    dwm.DwmSetWindowAttribute.argtypes = [wintypes.HWND, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD]
    dwm.DwmExtendFrameIntoClientArea.argtypes = [wintypes.HWND, ctypes.POINTER(_Margins)]
    return user, dwm


_user32, _dwm = _load()


class _Filter(QAbstractNativeEventFilter):
    def __init__(self, frame: WindowFrame) -> None:
        super().__init__()
        self._frame = frame

    def nativeEventFilter(self, _kind: Any, message: Any) -> Any:
        msg = wintypes.MSG.from_address(int(message))
        if msg.hWnd != self._frame.hwnd:
            return False, 0
        answer = self._frame.handle(msg.message, msg.wParam, msg.lParam)
        return (False, 0) if answer is None else (True, answer)


class WindowFrame(QObject):
    """Attach it to the window each time Windows creates one; closing the window destroys the old one."""

    changed = Signal()
    maxClicked = Signal()

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self.hwnd = 0
        self._window: QWindow | None = None
        self._filter = _Filter(self)
        self._filtering = False
        self._max_rect = (0.0, 0.0, 0.0, 0.0)
        self._over_max = self._down_max = False
        self._square = self._translucent = self._glass = False
        self._border = ""

    # --- lifetime ---

    def attach(self, window: QWindow) -> None:
        """Give *window* its Windows frame back. Call after the native window exists, before it is shown."""
        self._window = window
        if _user32 is None or QGuiApplication.platformName() != "windows":
            return
        self.hwnd = int(window.winId())
        if not self._filtering:
            QCoreApplication.instance().installNativeEventFilter(self._filter)
            self._filtering = True
        style = _user32.GetWindowLongPtrW(self.hwnd, _GWL_STYLE)
        if style & _FRAME_STYLE != _FRAME_STYLE:
            _user32.SetWindowLongPtrW(self.hwnd, _GWL_STYLE, style | _FRAME_STYLE)
        self._apply_look()
        _user32.SetWindowPos(self.hwnd, None, 0, 0, 0, 0, _SWP_REFRAME)

    def detach(self) -> None:
        """The window closed. Stop looking at the app's messages until it opens again."""
        self.hwnd = 0
        self._set_max(False, False)
        if self._filtering:
            QCoreApplication.instance().removeNativeEventFilter(self._filter)
            self._filtering = False

    def set_look(self, square: bool, translucent: bool, border: str) -> None:
        """*border* is #RRGGBB for the thin outline Windows draws, or '' for its own choice."""
        self._square, self._translucent, self._border = square, translucent, border
        self._apply_look()

    def _apply_look(self) -> None:
        if not self.hwnd:
            return
        self._attribute(_DWM_CORNERS, _CORNERS_SQUARE if self._square else _CORNERS_ROUND)
        color = 0xFFFFFFFF
        if self._border:
            raw = int(self._border.lstrip("#"), 16)
            color = (raw & 0xFF) << 16 | (raw & 0xFF00) | raw >> 16
        self._attribute(_DWM_BORDER, color)
        # Asking for a backdrop fails on Windows 10 and early Windows 11, where the window stays solid.
        glass = self._attribute(_DWM_BACKDROP, _BACKDROP_ACRYLIC if self._translucent else _BACKDROP_NONE)
        glass = glass and self._translucent
        edge = -1 if glass else 0
        _dwm.DwmExtendFrameIntoClientArea(self.hwnd, ctypes.byref(_Margins(edge, edge, edge, edge)))
        if glass != self._glass:
            self._glass = glass
            self.changed.emit()

    def _attribute(self, name: int, value: int) -> bool:
        data = ctypes.c_uint(value)
        return _dwm.DwmSetWindowAttribute(self.hwnd, name, ctypes.byref(data), ctypes.sizeof(data)) == 0

    # --- for the page ---

    @Property(bool, notify=changed)
    def glass(self) -> bool:
        """Windows is blurring what is behind the window, so it may be painted see-through."""
        return self._glass

    @Property(bool, notify=changed)
    def overMax(self) -> bool:
        return self._over_max

    @Property(bool, notify=changed)
    def downMax(self) -> bool:
        return self._down_max

    @Slot(float, float, float, float)
    def setMaxButton(self, x: float, y: float, width: float, height: float) -> None:
        """Where the maximise button is. Windows shows its snap layouts over that spot."""
        self._max_rect = (x, y, width, height)

    def _set_max(self, over: bool, down: bool) -> None:
        if (over, down) != (self._over_max, self._down_max):
            self._over_max, self._down_max = over, down
            self.changed.emit()

    # --- window messages ---

    def handle(self, message: int, wparam: int, lparam: int) -> int | None:
        """The answer for Windows, or None to leave the message to Qt."""
        if message == _WM_NCHITTEST:
            return self._hit_test(lparam)
        if message == _WM_NCCALCSIZE and wparam:
            if _user32.IsZoomed(self.hwnd) and not self._full_screen():
                self._keep_inside_screen(wintypes.RECT.from_address(lparam))
            return 0
        if message == _WM_NCACTIVATE and self._glass:
            # Acrylic turns grey on inactive windows. Painting it as active keeps the glass.
            return _user32.DefWindowProcW(self.hwnd, message, 1, -1)
        if message == _WM_NCMOUSELEAVE:
            self._set_max(False, False)
            return None
        if wparam == _HTMAXBUTTON:
            return self._max_button(message)
        return None

    def _max_button(self, message: int) -> int | None:
        if message == _WM_NCMOUSEMOVE:
            if not self._over_max:
                track = _TrackMouse(ctypes.sizeof(_TrackMouse), _TME_LEAVE_NONCLIENT, self.hwnd, 0)
                _user32.TrackMouseEvent(ctypes.byref(track))
            self._set_max(True, self._down_max)
            return None  # Windows needs it to open the snap layouts
        if message in (_WM_NCLBUTTONDOWN, _WM_NCLBUTTONDBLCLK):
            self._set_max(True, True)
            return 0
        if message == _WM_NCLBUTTONUP:
            clicked = self._down_max
            self._set_max(self._over_max, False)
            if clicked:
                self.maxClicked.emit()
            return 0
        return None

    def _full_screen(self) -> bool:
        return self._window is not None and bool(self._window.windowStates() & Qt.WindowState.WindowFullScreen)

    def _keep_inside_screen(self, rect: wintypes.RECT) -> None:
        # A maximised window is larger than the screen by its frame, which would cut off the page's edges.
        dpi = _user32.GetDpiForWindow(self.hwnd)
        padding = _user32.GetSystemMetricsForDpi(_SM_PADDING, dpi)
        across = _user32.GetSystemMetricsForDpi(_SM_FRAME_X, dpi) + padding
        down = _user32.GetSystemMetricsForDpi(_SM_FRAME_Y, dpi) + padding
        rect.left += across
        rect.right -= across
        rect.top += down
        rect.bottom -= down

    def _hit_test(self, lparam: int) -> int:
        if self._full_screen():
            return _HTCLIENT
        x = ctypes.c_short(lparam & 0xFFFF).value
        y = ctypes.c_short((lparam >> 16) & 0xFFFF).value
        rect = wintypes.RECT()
        _user32.GetWindowRect(self.hwnd, ctypes.byref(rect))
        scale = self._window.devicePixelRatio() if self._window is not None else 1.0
        if not _user32.IsZoomed(self.hwnd):
            near = _EDGE * scale
            edges = (x < rect.left + near, x >= rect.right - near, y < rect.top + near, y >= rect.bottom - near)
            if any(edges):
                return _EDGES.get(edges, _HTCLIENT)
        origin_x, origin_y = rect.left, rect.top
        if _user32.IsZoomed(self.hwnd):
            inner = wintypes.RECT(rect.left, rect.top, rect.right, rect.bottom)
            self._keep_inside_screen(inner)
            origin_x, origin_y = inner.left, inner.top
        left, top, width, height = (side * scale for side in self._max_rect)
        if width and left <= x - origin_x < left + width and top <= y - origin_y < top + height:
            return _HTMAXBUTTON
        if self._over_max:
            self._set_max(False, False)
        return _HTCLIENT
