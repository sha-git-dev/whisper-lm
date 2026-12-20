"""The WhisperLM window: connects the pages (QML) to the rest of the app."""

from __future__ import annotations

import ctypes
from dataclasses import replace
import logging
from pathlib import Path
import sys
from typing import Any, Callable

from PySide6.QtCore import Property, QObject, QRect, QSize, Qt, QUrl, Signal, Slot
from PySide6.QtGui import QCursor, QDesktopServices, QFontDatabase, QGuiApplication, QIcon
from PySide6.QtQml import QQmlApplicationEngine
from PySide6.QtQuick import QQuickWindow
from PySide6.QtWidgets import QFileDialog

from whisper_lm import about
from whisper_lm.config import AppConfig, get_data_root
from whisper_lm.history import HistoryEntry
from whisper_lm.hub.frame import WindowFrame
from whisper_lm.hub.home import HistoryController
from whisper_lm.hub.images import ArtProvider
from whisper_lm.hub.options import OptionsController
from whisper_lm.hub.recordings import MeetingsController
from whisper_lm.hub.words import WordsController
from whisper_lm.meetings import MeetingRecord
from whisper_lm.themes import THEMES, Theme, get_theme, opaque
from whisper_lm.updater import UpdateInfo

_logger = logging.getLogger("whisper_lm")

PAGES = ("home", "meetings", "dictionary", "settings", "about")
_HERE = Path(__file__).resolve().parent
_SPI_GETCLIENTAREAANIMATION = 0x1042


def windows_animations_on() -> bool:
    """Windows' own "Animation effects" switch."""
    if sys.platform != "win32":
        return True
    on = ctypes.c_int(1)
    ok = ctypes.windll.user32.SystemParametersInfoW(_SPI_GETCLIENTAREAANIMATION, 0, ctypes.byref(on), 0)
    return bool(on.value) if ok else True


def _about_page() -> dict[str, Any]:
    return {
        "summary": about.APP_SUMMARY,
        "builtWith": about.BUILT_WITH,
        "support": about.SUPPORT_TEXT,
        "website": about.WEBSITE_URL,
        "links": [
            {"label": "Website", "url": about.WEBSITE_URL},
            {"label": "Source code", "url": about.REPO_URL},
            {"label": "What's new", "url": about.RELEASES_URL},
            {"label": "Report a problem", "url": about.ISSUES_URL},
        ],
        "shares": [{"label": target.label, "url": target.url} for target in about.SHARE_TARGETS],
        "coins": [
            {
                "symbol": coin.symbol,
                "name": coin.name,
                "address": coin.address,
                "note": f"{coin.note} After you paste, check that it ends in {coin.address[-6:]}.",
            }
            for coin in about.SUPPORT_COINS
        ],
    }


class Shell(QObject):
    """What every page can see: the design, the page on screen, setup progress and small actions."""

    themeChanged = Signal()
    motionChanged = Signal()
    pageChanged = Signal()
    statusChanged = Signal()
    keysChanged = Signal()

    def __init__(self, get_config: Callable[[], AppConfig], on_copy: Callable[[str], None], parent: QObject) -> None:
        super().__init__(parent)
        self._config = get_config
        self._on_copy = on_copy
        self._fonts: set[str] = set()
        self._theme = get_theme(get_config().ui_theme)
        self._page = PAGES[0]
        self._status = "Ready"
        self._setup: dict[str, Any] = {"active": False, "text": "", "percent": 0, "failed": False}
        self.load_fonts(self._theme)

    def sync(self) -> None:
        theme = get_theme(self._config().ui_theme)
        if theme is not self._theme:
            self.load_fonts(theme)
            self._theme = theme
            self.themeChanged.emit()
        self.motionChanged.emit()
        self.keysChanged.emit()

    def load_fonts(self, theme: Theme) -> None:
        for name in theme.fonts:
            if name not in self._fonts:
                self._fonts.add(name)
                if QFontDatabase.addApplicationFont(str(_HERE / "fonts" / f"{name}.ttf")) < 0:
                    _logger.warning("Font %s did not load", name)

    # --- design ---

    @property
    def look(self) -> Theme:
        return self._theme

    @Property("QVariantMap", notify=themeChanged)
    def theme(self) -> dict[str, Any]:
        return self._theme.as_map()

    @Property("QVariantList", constant=True)
    def themes(self) -> list[dict[str, Any]]:
        return [theme.as_map() for theme in THEMES.values()]

    @Slot()
    def loadDesigns(self) -> None:
        """The design picker writes each name in its own typeface."""
        for theme in THEMES.values():
            self.load_fonts(theme)

    @Property(bool, notify=motionChanged)
    def motion(self) -> bool:
        mode = self._config().ui_motion
        return windows_animations_on() if mode == "system" else mode != "off"

    # --- pages ---

    @Property(str, notify=pageChanged)
    def page(self) -> str:
        return self._page

    @Slot(str)
    def goTo(self, page: str) -> None:
        if page in PAGES and page != self._page:
            self._page = page
            self.pageChanged.emit()

    # --- status ---

    @Property(str, notify=statusChanged)
    def status(self) -> str:
        return self._status

    @Property("QVariantMap", notify=statusChanged)
    def setup(self) -> dict[str, Any]:
        return self._setup

    def set_status(self, message: str, percent: int) -> None:
        self._status = message or "Ready"
        self._setup = {
            "active": percent >= 0,
            "text": message,
            "percent": max(0, min(100, percent)),
            "failed": percent >= 0 and "failed" in message.lower(),
        }
        self.statusChanged.emit()

    # --- shortcuts, shown as keys ---

    @Property("QStringList", notify=keysChanged)
    def holdKeys(self) -> list[str]:
        return _key_names(self._config().hotkey_hold)

    @Property("QStringList", notify=keysChanged)
    def toggleKeys(self) -> list[str]:
        return _key_names(self._config().hotkey_toggle)

    # --- small actions ---

    @Property("QVariantMap", constant=True)
    def about(self) -> dict[str, Any]:
        return _about_page()

    @Slot(str)
    def copy(self, text: str) -> None:
        self._on_copy(text)

    @Slot(str)
    def openLink(self, url: str) -> None:
        QDesktopServices.openUrl(QUrl(url))


def _key_names(hotkey: str) -> list[str]:
    return [part.replace("_", " ").title() for part in hotkey.split("+") if part]


class FlowHubWindow(QObject):
    """The app talks to the window through this object. The window itself is built when first opened."""

    history_added = Signal(object)
    history_loaded = Signal(list)
    meetings_updated = Signal(list)
    meeting_state_changed = Signal(str, str)  # ("recording" | "cleaning" | "summarizing" | "idle", app_name)
    runtime_status_changed = Signal(str, int)  # (message, percent); a negative percent means nothing is in progress
    open_page_requested = Signal(str)
    update_available = Signal(object, bool)  # (UpdateInfo, ask in a dialog)
    update_checked = Signal(str)  # a check that found nothing to install, and why
    cloud_status_changed = Signal(str)
    auto_dictionary_updated = Signal(list)
    quit_requested = Signal()
    theme_changed = Signal(str)

    def __init__(
        self,
        config: AppConfig,
        on_save_config: Callable[[AppConfig], None],
        on_copy_text: Callable[[str], None],
        on_start_meeting: Callable[[], None] | None = None,
        on_stop_meeting: Callable[[], None] | None = None,
        on_delete_meeting: Callable[[str], None] | None = None,
        on_toggle_meeting_auto: Callable[[bool], None] | None = None,
        on_summarize_meeting: Callable[[str], None] | None = None,
        on_clear_history: Callable[[], None] | None = None,
        on_relearn_dictionary: Callable[[], None] | None = None,
        on_check_updates: Callable[[], None] | None = None,
        on_install_update: Callable[[Any], None] | None = None,
        on_skip_update: Callable[[str], None] | None = None,
        meetings_dir: Path | None = None,
    ) -> None:
        super().__init__()
        self.config = config
        self._on_save_config = on_save_config
        self._view: QQuickWindow | None = None
        self._engine: QQmlApplicationEngine | None = None
        self._placed = False
        folder = meetings_dir or config.resolve_data_path(config.meetings_dir, base_dir=get_data_root())

        def nothing(*_args: Any) -> None:
            return None

        self.shell = Shell(lambda: self.config, on_copy_text, self)
        self.history = HistoryController(on_copy_text, on_clear_history or nothing, self)
        self.words = WordsController(lambda: self.config, self._save, on_relearn_dictionary or nothing, self)
        self.meetings = MeetingsController(
            directory=lambda: folder,
            on_copy=on_copy_text,
            on_start=on_start_meeting or nothing,
            on_stop=on_stop_meeting or nothing,
            on_delete=on_delete_meeting or nothing,
            on_summarize=on_summarize_meeting or nothing,
            on_auto=on_toggle_meeting_auto or nothing,
            auto_enabled=lambda: self.config.meeting_auto_detect,
            parent=self,
        )
        self.options = OptionsController(
            get_config=lambda: self.config,
            save=self._save,
            choose_folder=self._choose_folder,
            on_check_updates=on_check_updates or nothing,
            on_install_update=on_install_update or nothing,
            on_skip_update=on_skip_update or nothing,
            parent=self,
        )
        self.frame = WindowFrame(self)
        self.frame.maxClicked.connect(self._toggle_maximized)
        self.words.sync()
        self._dress()

        # These arrive from background threads. A signal brings them to this one.
        self.history_added.connect(self._add_history)
        self.history_loaded.connect(self.history.load)
        self.meetings_updated.connect(self._set_meetings)
        self.meeting_state_changed.connect(self.meetings.set_status)
        self.runtime_status_changed.connect(self.shell.set_status)
        self.open_page_requested.connect(self.open_page)
        self.update_available.connect(self._offer_update)
        self.update_checked.connect(self.options.update_checked)
        self.cloud_status_changed.connect(self.options.set_backup_news)
        self.auto_dictionary_updated.connect(self.words.learned)

    # --- the window ---

    def open_page(self, page: str) -> None:
        self.shell.goTo(page)
        self.show()
        view = self._build()
        view.raise_()
        view.requestActivate()

    def show(self) -> None:
        view = self._build()
        if view.isVisible():
            if view.windowStates() & Qt.WindowState.WindowMinimized:
                view.showNormal()
            return
        if not self._placed or not _on_a_screen(view.geometry()):
            self._placed = True
            view.setGeometry(_first_place(view.size()))
        view.winId()  # creates the native window, so it can get its frame before anyone sees it
        self.frame.attach(view)
        self.shell.motionChanged.emit()
        view.show()

    def hide(self) -> None:
        if self._view is not None:
            self._view.hide()

    def close(self) -> bool:
        return self._view.close() if self._view is not None else True

    def isVisible(self) -> bool:
        return self._view is not None and self._view.isVisible()

    def windowTitle(self) -> str:
        return "WhisperLM"

    def prepare(self) -> None:
        """Build the window without showing it, so it opens at once later."""
        self._build()

    def _build(self) -> QQuickWindow:
        if self._view is None:
            from whisper_lm.ui import render_brand_pixmap

            QQuickWindow.setDefaultAlphaBuffer(True)  # for the glass design; decided before any window exists
            engine = QQmlApplicationEngine(self)
            engine.setOutputWarningsToStandardError(False)
            engine.warnings.connect(_log_qml_warnings)
            self._art = ArtProvider()
            engine.addImageProvider("art", self._art)
            context = engine.rootContext()
            for name, value in (
                ("app", self.shell),
                ("history", self.history),
                ("words", self.words),
                ("meetings", self.meetings),
                ("options", self.options),
                ("frame", self.frame),
            ):
                context.setContextProperty(name, value)
            engine.load(QUrl.fromLocalFile(str(_HERE / "qml" / "Main.qml")))
            if not engine.rootObjects():
                raise RuntimeError("The WhisperLM window could not be built, see the log for details")
            self._engine = engine
            view = engine.rootObjects()[0]
            view.setIcon(QIcon(render_brand_pixmap(64)))
            # A closed window should cost nothing while the app waits in the tray.
            view.setPersistentGraphics(False)
            view.setPersistentSceneGraph(False)
            view.visibleChanged.connect(self._on_visible)
            self._view = view
        return self._view

    def _on_visible(self, visible: bool) -> None:
        if not visible:
            self.options.stopMic()
            self.frame.detach()

    def _toggle_maximized(self) -> None:
        view = self._view
        if view is not None:
            if view.windowStates() & Qt.WindowState.WindowMaximized:
                view.showNormal()
            else:
                view.showMaximized()

    def _choose_folder(self, start: str) -> str:
        dialog = QFileDialog(None, "Choose a folder for backups", start)
        dialog.setFileMode(QFileDialog.FileMode.Directory)
        dialog.setOption(QFileDialog.Option.ShowDirsOnly, True)
        dialog.winId()
        if self._view is not None and dialog.windowHandle() is not None:
            dialog.windowHandle().setTransientParent(self._view)
        chosen = dialog.selectedFiles() if dialog.exec() else []
        return str(Path(chosen[0])) if chosen else ""

    # --- settings ---

    def _save(self, **changes: Any) -> None:
        self.config = replace(self.config, **changes)
        self._on_save_config(self.config)
        if "ui_theme" in changes:
            self._dress()
        if changes.keys() & {"ui_theme", "ui_motion", "hotkey_hold", "hotkey_toggle"}:
            self.shell.sync()

    def sync_from_config(self, cfg: AppConfig) -> None:
        """The settings changed somewhere else: the tray menu, the floating bar or a restored backup."""
        self.config = cfg
        self.shell.sync()
        self.words.sync()
        self.options.sync()
        self.meetings.sync()

    def _dress(self) -> None:
        theme = get_theme(self.config.ui_theme)
        border = "" if theme.translucent else opaque(theme.control_line, theme.ground)
        self.frame.set_look(theme.square_window, theme.translucent, border)
        self.theme_changed.emit(theme.id)

    # --- news from the app ---

    def _add_history(self, entry: HistoryEntry) -> None:
        self.history.add(entry)

    def _set_meetings(self, records: list[MeetingRecord]) -> None:
        self.meetings.load(records)

    def _offer_update(self, info: UpdateInfo, ask: bool) -> None:
        self.options.offer_update(info, ask)

    def stop_audio_playback(self) -> None:
        self.meetings.releaseMedia.emit()

    def shut(self) -> None:
        """The app is quitting: let go of files, microphone and window."""
        self.stop_audio_playback()
        self.options.stopMic()
        self.meetings.close()
        self.close()
        if self._engine is not None:
            self._engine.deleteLater()
            self._engine = self._view = None


def _first_place(size: QSize) -> QRect:
    """Centred on the screen in use, and never larger than it."""
    screen = QGuiApplication.screenAt(QCursor.pos()) or QGuiApplication.primaryScreen()
    area = screen.availableGeometry()
    width, height = min(size.width(), area.width() - 32), min(size.height(), area.height() - 32)
    return QRect(area.x() + (area.width() - width) // 2, area.y() + (area.height() - height) // 2, width, height)


def _on_a_screen(place: QRect) -> bool:
    return any(screen.availableGeometry().intersects(place) for screen in QGuiApplication.screens())


def _log_qml_warnings(warnings: list[Any]) -> None:
    for warning in warnings:
        _logger.warning("Window: %s", warning.toString())
