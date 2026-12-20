"""Load the actual QML pages without opening a desktop window."""
import logging

from PySide6.QtCore import QCoreApplication, QEvent
from PySide6.QtWidgets import QApplication

from whisper_lm.config import AppConfig
from whisper_lm.hub.window import FlowHubWindow
from whisper_lm.meetings import MeetingRecord


def test_hub_pages(tmp_path, caplog):
    qt = QApplication.instance() or QApplication([])
    cfg = AppConfig(auto_dictionary_enabled=True, auto_dictionary=["Example"], custom_dictionary=["Existing"])
    hub = FlowHubWindow(cfg, lambda _: None, lambda _: None, meetings_dir=tmp_path)
    hub.meetings.load([MeetingRecord(id="test", title="Review", app_name="Zoom",
                                     started_at="2026-12-18 12:00", status="completed",
                                     raw_transcript="[00:02] You: Hello")])
    with caplog.at_level(logging.WARNING):
        hub.prepare()
        for theme in ("midnight", "comic", "glass", "paper"):
            hub.options.pick("ui_theme", theme)
            for page in ("dictionary", "meetings", "settings", "about", "home"):
                hub.shell.goTo(page)
                for size in ((480, 520), (1080, 740)):
                    hub._view.resize(*size)
                    qt.processEvents()
        hub.shell.goTo("dictionary")
        hub.words.accept("example")
        qt.processEvents()
        assert hub.words.words.count == 2
        hub.shut()
        QCoreApplication.sendPostedEvents(None, QEvent.DeferredDelete)
    assert "Window:" not in caplog.text
