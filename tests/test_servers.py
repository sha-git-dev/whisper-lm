"""The engines behind dictation, on PCs that are not like the developer's."""

from __future__ import annotations

import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import pytest

from whisper_lm import servers
from whisper_lm.config import AppConfig
from whisper_lm.servers import ServerManager


class _Ok(BaseHTTPRequestHandler):
    def do_GET(self) -> None:  # noqa: N802
        self.send_response(200)
        self.end_headers()

    def log_message(self, *args: object) -> None:
        pass


class _FakeProcess:
    """Stands in for an engine: running, or stopped with an exit code."""

    def __init__(self, returncode: int | None) -> None:
        self.returncode = returncode
        self._handle = 0

    def poll(self) -> int | None:
        return self.returncode

    def terminate(self) -> None:
        self.returncode = 0

    def wait(self, timeout: float | None = None) -> int | None:
        return self.returncode


@pytest.fixture
def engines(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    """A ServerManager whose engines are fakes. `refuse` decides which commands exit at once."""
    web = [HTTPServer(("127.0.0.1", 0), _Ok) for _ in range(2)]
    for server in web:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    for name in ("whisper.exe", "llama.exe", "asr.bin", "llm.gguf"):
        (tmp_path / name).write_bytes(b"x")
    config = AppConfig(
        whisper_server_path=str(tmp_path / "whisper.exe"),
        whisper_model_path=str(tmp_path / "asr.bin"),
        whisper_port=web[0].server_port,
        llama_server_path=str(tmp_path / "llama.exe"),
        llama_model_path=str(tmp_path / "llm.gguf"),
        llama_port=web[1].server_port,
    )
    manager = ServerManager(config, log_dir=tmp_path / "logs")
    manager.commands = []
    manager.refuse = lambda cmd: False

    def popen(cmd: list[str], **kwargs: object) -> _FakeProcess:
        manager.commands.append(cmd)
        return _FakeProcess(1 if manager.refuse(cmd) else None)

    monkeypatch.setattr(servers.subprocess, "Popen", popen)
    yield manager
    manager.stop()
    for server in web:
        server.shutdown()


def _llama_commands(manager: ServerManager) -> list[list[str]]:
    return [cmd for cmd in manager.commands if cmd[0].endswith("llama.exe")]


def test_cleanup_engine_uses_the_configured_card(engines):
    engines.start(wait_timeout_s=5)

    (cmd,) = _llama_commands(engines)
    assert cmd[cmd.index("--device") + 1] == engines.config.llama_device
    assert engines.llama_running


def test_cleanup_engine_picks_for_itself_when_the_card_is_missing(engines):
    """llama-server exits with "invalid device: Vulkan0" on a PC without a Vulkan driver."""
    engines.refuse = lambda cmd: cmd[0].endswith("llama.exe") and "--device" in cmd

    engines.start(wait_timeout_s=5)

    first, second = _llama_commands(engines)
    assert "--device" in first
    assert "--device" not in second and "--gpu-layers" not in second
    assert engines.llama_running


def test_dictation_starts_even_if_the_cleanup_engine_cannot_run(engines):
    engines.refuse = lambda cmd: cmd[0].endswith("llama.exe")

    engines.start(wait_timeout_s=5)

    assert not engines.llama_running
    assert engines.ensure_llama_started(wait_timeout_s=5) is False


def test_start_still_fails_without_speech_recognition(engines):
    engines.refuse = lambda cmd: cmd[0].endswith("whisper.exe")

    with pytest.raises(RuntimeError, match="whisper-server"):
        engines.start(wait_timeout_s=5)
