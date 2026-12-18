"""Tests for joining live chunks with the tail and never losing text when focus changed."""

from pathlib import Path
from types import SimpleNamespace

import numpy as np
from PySide6.QtWidgets import QApplication

from whisper_lm.app import WhisperLMApp
from whisper_lm.config import AppConfig
from whisper_lm.injector import WindowContext
from whisper_lm.streaming import ChunkResult


def _make_app(monkeypatch, tmp_path: Path) -> WhisperLMApp:
    QApplication.instance() or QApplication([])
    cfg = AppConfig(vad_enabled=False, llm_cleanup_enabled=False, activation_sound_enabled=False)
    app = WhisperLMApp(cfg, QApplication.instance(), data_root=tmp_path)  # type: ignore[arg-type]
    app.hud.hide()
    app.tray.hide()
    app.cloud_sync = SimpleNamespace(trigger_async=lambda: None)  # type: ignore[assignment]
    return app


def test_live_chunks_and_tail_are_joined_and_pasted(monkeypatch, tmp_path: Path) -> None:
    app = _make_app(monkeypatch, tmp_path)
    prompts: list[str | None] = []

    def fake_transcribe(wav: bytes, prompt: str | None = None):
        prompts.append(prompt)
        return SimpleNamespace(text="and the tail.", detected_language="en")

    app.asr = SimpleNamespace(transcribe=fake_transcribe)  # type: ignore[assignment]
    app.recorder = SimpleNamespace(_active_rate=16000)  # type: ignore[assignment]
    pasted: list[str] = []
    monkeypatch.setattr("whisper_lm.app.is_window_focused", lambda hwnd: True)
    monkeypatch.setattr("whisper_lm.app.paste_text_at_cursor", lambda text, **kw: pasted.append(text) or True)

    live = SimpleNamespace(finish=lambda: ChunkResult(
        raw_parts=["First part."], cleaned_parts=["First part."], pending_raw="", consumed_native=16000 * 5,
    ))
    samples = np.full(16000 * 7, 0.1, dtype=np.float32)
    ctx = WindowContext(hwnd=123, app_name="notepad.exe", window_title="x")
    app._process_audio_worker(samples, ctx, live)  # type: ignore[arg-type]

    assert pasted == ["First part. and the tail."]
    assert prompts and prompts[0] and prompts[0].endswith("First part.")
    saved = app.history_store.list_all()
    assert saved[0].raw_text == "First part. and the tail."


def test_text_goes_to_clipboard_when_original_window_cannot_be_focused(monkeypatch, tmp_path: Path) -> None:
    app = _make_app(monkeypatch, tmp_path)
    clip: list[str] = []
    pasted: list[str] = []
    monkeypatch.setattr("whisper_lm.app.is_window_focused", lambda hwnd: False)
    monkeypatch.setattr("whisper_lm.app.focus_window", lambda hwnd: False)
    monkeypatch.setattr("whisper_lm.app.set_clipboard_text", lambda text: clip.append(text) or True)
    monkeypatch.setattr("whisper_lm.app.paste_text_at_cursor", lambda text, **kw: pasted.append(text) or True)

    outcome = app._deliver_text("hello there", WindowContext(hwnd=55, app_name="a", window_title="b"))
    assert outcome == "clipboard"
    assert clip == ["hello there"] and pasted == []


def test_refocuses_original_window_before_pasting(monkeypatch, tmp_path: Path) -> None:
    app = _make_app(monkeypatch, tmp_path)
    order: list[str] = []
    monkeypatch.setattr("whisper_lm.app.is_window_focused", lambda hwnd: False)
    monkeypatch.setattr("whisper_lm.app.focus_window", lambda hwnd: order.append(f"focus:{hwnd}") or True)
    monkeypatch.setattr("whisper_lm.app.paste_text_at_cursor", lambda text, **kw: order.append("paste") or True)

    assert app._deliver_text("hi", WindowContext(hwnd=77, app_name="a", window_title="b")) == "pasted"
    assert order == ["focus:77", "paste"]
